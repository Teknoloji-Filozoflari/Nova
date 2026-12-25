//! Modalların çizimi: onay, özel araç formu/gözden geçirme, proje seçici,
//! proje ekleme ve geçmiş.
//!
//! Modal, mevcut ekranın üstüne ortalanmış bir kutuda çizilir. Hiçbir yerde
//! sabit piksel genişliği varsayılmaz: kutu terminale göre küçülür, uzun
//! metinler karakter sayılarak kesilir (Türkçe karakterlerde panik olmaz).

use super::truncate;
use crate::app::form::{Field, ToolForm, FIELD_ORDER};
use crate::app::modal::{ConfirmAction, Modal, PracticeSession, UpdateStatus};
use crate::app::state::relative_time;
use crate::app::App;
use crate::file_picker::FilePickerState;
use crate::i18n::Msg;
use crate::update::{GitHubRelease, UpdateCheck, Version};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::ListState;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};
use ratatui::Frame;

thread_local! {
    /// Çizilen karenin teması. Pencereleri çizen işlevlerin çoğu `App` almaz;
    /// değer her karede [`draw`] başında yazılır.
    static THEME: std::cell::Cell<crate::ui::UiTheme> = const {
        std::cell::Cell::new(crate::ui::UiTheme::Default)
    };
}

/// Modal vurgu: seçili temanın vurgusu (varsayılan mock cyan, `#00e5ff`).
fn modal_accent() -> Color {
    THEME.get().palette().accent
}
fn modal_accent_on() -> Color {
    THEME.get().palette().accent_on
}

/// Modallar için en fazla kutu genişliği.
const MODAL_MAX_WIDTH: u16 = 84;
/// Kutunun ekran kenarına bırakacağı en az boşluk (her yanda).
const MODAL_MARGIN: u16 = 2;

/// Modal kutusunun dikdörtgeni: `satır sayısı`na göre ortalanmış.
fn modal_area(area: Rect, width: u16, lines: u16) -> Rect {
    let max_w = area.width.saturating_sub(MODAL_MARGIN * 2).max(1);
    let w = width.min(MODAL_MAX_WIDTH).min(max_w);
    // Kutu başlık + içerik + kenarlık ister; terminal çok küçükse ekran
    // sınırı geçerlidir (taşmak yerine kırpılır).
    let h = (lines + 2).min(area.height);
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w, h)
}

/// Fareyle tıklanan pencere satırı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowHit {
    /// Satırın ait olduğu öğe: liste satırı ya da form alanı.
    pub item: usize,
    /// Çizimde seçili (vurgulu) öğe.
    pub selected: Option<usize>,
}

/// `(x, y)` ekran noktasına düşen pencere satırı.
///
/// Satırları seçilebilen pencerelerde (listeler, dosya seçici, formlar)
/// çalışır. Kutunun dışı, kenarlık, başlık, boşluk ve ipucu satırları ile
/// öteki pencereler `None` verir. `screen`, çizimdeki `Frame::area` ile
/// aynı olmalıdır.
pub fn row_at(app: &App, screen: Rect, x: u16, y: u16) -> Option<RowHit> {
    if let Modal::FilePicker { state } = &app.modal {
        return file_picker_row_at(state, screen, x, y);
    }
    let plan = plan_for(app, screen)?;
    let item = plan.item_at(x, y)?;
    Some(RowHit {
        item,
        selected: plan.selected,
    })
}

/// Satır planıyla çizilen açık pencerenin planı; öteki pencerelerde `None`.
fn plan_for(app: &App, screen: Rect) -> Option<ModalPlan<'_>> {
    let plan = match &app.modal {
        Modal::ProjectPicker { index } => plan_picker(screen, app, *index),
        Modal::ChecklistTargetPicker { index } => plan_checklist_target_picker(screen, app, *index),
        Modal::History => plan_history(screen, app),
        Modal::Palette { query, index } => plan_palette(screen, app, query, *index),
        Modal::Updates { index } => plan_updates(screen, app, *index),
        Modal::StoreProfiles { index } => plan_store_profiles(screen, app, *index),
        Modal::StoreInstalledMenu { name, index, .. } => {
            plan_store_installed_menu(screen, name, *index)
        }
        Modal::StoreManualMenu {
            name,
            index,
            options,
            ..
        } => plan_store_manual_menu(screen, app, name, *index, options),
        Modal::ToolActionsMenu {
            tool_id,
            name,
            index,
        } => plan_tool_actions_menu(screen, app, tool_id, name, *index),
        Modal::Onboarding { index } => plan_onboarding(screen, app, *index),
        Modal::ToolForm(form) => plan_form(screen, form, app.ui_lang()),
        Modal::Settings {
            preferred_terminal,
            default_working_dir,
            theme,
            default_ai_tool,
            default_image_app,
            default_video_app,
            language,
            focus,
            error,
        } => plan_settings(
            screen,
            app,
            SettingsValues {
                preferred_terminal,
                default_working_dir,
                theme,
                default_ai_tool,
                default_image_app,
                default_video_app,
                language,
            },
            *focus,
            error.as_deref(),
        ),
        _ => return None,
    };
    Some(plan)
}

/// Dosya seçici tüm ekranı kaplayan kenarlıklı bir listedir
/// ([`draw_file_picker`]); seçime göre kaydırılır.
fn file_picker_row_at(state: &FilePickerState, screen: Rect, x: u16, y: u16) -> Option<RowHit> {
    if x <= screen.x || x.saturating_add(1) >= screen.right() {
        return None;
    }
    let item = super::list_index_at_y(
        y,
        screen.y,
        screen.height,
        state.selected,
        state.entries.len(),
    )?;
    Some(RowHit {
        item,
        selected: Some(state.selected),
    })
}

/// Satırlarla çizilen bir pencerenin planı: kutu, satırlar ve her satırın
/// ait olduğu öğe (liste satırı ya da form alanı).
///
/// **Tek kaynak:** hem çizim hem fare eşlemesi ([`row_at`]) aynı planı
/// kullanır; ayrı hesaplanırsa tıklamalar satır kayar.
struct ModalPlan<'a> {
    /// Kutunun ekrandaki yeri (kenarlık dahil).
    area: Rect,
    /// Kutudaki satırlar; `owners` ile aynı uzunlukta.
    lines: Vec<Line<'a>>,
    /// Satırın ait olduğu öğe; başlık, boşluk ve ipucu satırlarında `None`.
    owners: Vec<Option<usize>>,
    /// Çizimde vurgulu (seçili ya da odaklı) öğe.
    selected: Option<usize>,
    /// Uzun satırlar sarılır mı? Sarılan satır birden çok ekran satırı kaplar.
    wrap: bool,
}

impl ModalPlan<'_> {
    /// Satırları kutunun iç alanına çizer.
    fn render(self, f: &mut Frame, inner: Rect) {
        f.render_widget(plan_paragraph(self.lines, self.wrap), inner);
    }

    /// `(x, y)` noktasındaki satırın öğesi.
    fn item_at(&self, x: u16, y: u16) -> Option<usize> {
        let inner = Block::default().borders(Borders::ALL).inner(self.area);
        if x < inner.x || x >= inner.right() || y < inner.y || y >= inner.bottom() {
            return None;
        }
        let row = usize::from(y - inner.y);
        // Satır, kendinden önceki satırların kapladığı ekran satırlarından
        // sonra başlar. Paragraf ön ekiyle sayılır: sarma, çizimdeki aynı
        // sarıcıyla hesaplanır.
        (0..self.lines.len())
            .find_map(|i| {
                let end =
                    plan_paragraph(self.lines[..=i].to_vec(), self.wrap).line_count(inner.width);
                (row < end).then_some(self.owners[i])
            })
            .flatten()
    }
}

/// Plan satırlarının paragrafı (`wrap` ise uzun satırlar sarılır).
fn plan_paragraph(lines: Vec<Line<'_>>, wrap: bool) -> Paragraph<'_> {
    let paragraph = Paragraph::new(lines);
    if wrap {
        paragraph.wrap(Wrap { trim: false })
    } else {
        paragraph
    }
}

/// Plan satırları: her satır, ait olduğu öğeyle birlikte eklenir.
#[derive(Default)]
struct Rows<'a> {
    lines: Vec<Line<'a>>,
    owners: Vec<Option<usize>>,
}

impl<'a> Rows<'a> {
    /// Hiçbir öğeye ait olmayan satır (başlık, boşluk, ipucu).
    fn push(&mut self, line: impl Into<Line<'a>>) {
        self.lines.push(line.into());
        self.owners.push(None);
    }

    /// `item` öğesine ait satır: tıklanınca o öğe seçilir.
    fn push_item(&mut self, item: usize, line: impl Into<Line<'a>>) {
        self.lines.push(line.into());
        self.owners.push(Some(item));
    }

    /// Satır sayısı (kutu yüksekliği için).
    fn height(&self) -> u16 {
        self.lines.len() as u16
    }

    /// Satırları `area` kutusuna yerleştirir.
    fn plan(self, area: Rect, selected: Option<usize>, wrap: bool) -> ModalPlan<'a> {
        ModalPlan {
            area,
            lines: self.lines,
            owners: self.owners,
            selected,
            wrap,
        }
    }
}

/// Açık modalı çizer; modal yoksa hiçbir şey yapmaz.
pub fn draw(f: &mut Frame, app: &App) {
    THEME.set(app.ui_theme());
    let area = f.area();
    if area.width == 0 || area.height == 0 {
        return;
    }
    match &app.modal {
        Modal::None => {}
        Modal::Confirm { question, action } => draw_confirm(f, area, question, action),
        Modal::ToolForm(form) => draw_form(f, area, form, app.ui_lang()),
        Modal::ToolReview { valid, .. } => draw_review(f, area, valid, app.ui_lang()),
        Modal::ProjectPicker { index } => draw_picker(f, area, app, *index),
        Modal::ProjectAdd { input, error } => draw_project_add(f, area, input, error.as_deref()),
        Modal::ChecklistTargetPicker { index } => {
            draw_checklist_target_picker(f, area, app, *index)
        }
        Modal::ChecklistTargetAdd { input, error } => {
            draw_checklist_target_add(f, area, app, input, error.as_deref())
        }
        Modal::History => draw_history(f, area, app),
        Modal::Palette { query, index } => draw_palette(f, area, app, query, *index),
        Modal::Updates { index } => draw_updates(f, area, app, *index),
        Modal::StoreProfiles { index } => draw_store_profiles(f, area, app, *index),
        Modal::Settings {
            preferred_terminal,
            default_working_dir,
            theme,
            default_ai_tool,
            default_image_app,
            default_video_app,
            language,
            focus,
            error,
        } => draw_settings(
            f,
            area,
            app,
            SettingsValues {
                preferred_terminal,
                default_working_dir,
                theme,
                default_ai_tool,
                default_image_app,
                default_video_app,
                language,
            },
            *focus,
            error.as_deref(),
        ),
        Modal::FilePicker { state } => draw_file_picker(f, area, state),
        Modal::UpdateCheck {
            status,
            check,
            error,
        } => draw_update_check(
            f,
            area,
            app.ui_lang(),
            status,
            check.as_ref(),
            error.as_deref(),
        ),
        Modal::UpdateConfirm {
            current,
            latest,
            release,
        } => draw_update_confirm(f, area, current, latest, release),
        Modal::StoreInstalledMenu { name, index, .. } => {
            draw_store_installed_menu(f, area, name, *index)
        }
        Modal::StoreManualMenu {
            name,
            index,
            options,
            ..
        } => draw_store_manual_menu(f, area, app, name, *index, options),
        Modal::StoreManualCommand {
            name,
            label,
            command,
            source_url,
            ..
        } => draw_store_manual_command(f, area, app, name, label, command, source_url.as_deref()),
        Modal::ToolActionsMenu {
            tool_id,
            name,
            index,
        } => draw_tool_actions_menu(f, area, app, tool_id, name, *index),
        Modal::Onboarding { index } => draw_onboarding(f, area, app, *index),
        Modal::Practice(session) => draw_practice(f, area, app, session),
        Modal::CheatSheet { message } => draw_cheat_sheet(f, area, app, message.as_deref()),
        Modal::JobProgress {
            kind,
            title,
            command,
            phase,
            status_line,
            log,
            log_scroll,
            spinner,
            done,
        } => draw_job_progress(
            f,
            area,
            JobProgressView {
                kind: *kind,
                title,
                command,
                phase,
                status_line,
                log,
                log_scroll: *log_scroll,
                spinner: *spinner,
                done: done.as_ref(),
            },
        ),
    }
}

/// [`draw_job_progress`] parametre demeti (clippy `too_many_arguments`).
struct JobProgressView<'a> {
    kind: crate::progress::JobKind,
    title: &'a str,
    command: &'a str,
    phase: &'a str,
    status_line: &'a str,
    log: &'a [String],
    log_scroll: u16,
    spinner: u8,
    done: Option<&'a Result<String, String>>,
}

fn draw_job_progress(f: &mut Frame, screen: Rect, view: JobProgressView<'_>) {
    let JobProgressView {
        kind,
        title,
        command,
        phase,
        status_line,
        log,
        log_scroll,
        spinner,
        done,
    } = view;
    let width = 72
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(40);
    let height = 18.min(screen.height.saturating_sub(2)).max(10);
    let area = modal_area(screen, width, height.saturating_sub(2));
    f.render_widget(Clear, area);

    let frames = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
    let spin = frames[(spinner as usize) % frames.len()];
    let (header_fg, mark) = match done {
        None => (modal_accent(), spin.to_string()),
        Some(Ok(_)) => (Color::Green, "✓".into()),
        Some(Err(_)) => (Color::Red, "✗".into()),
    };

    let inner_w = area.width.saturating_sub(2) as usize;
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(Span::styled(
        format!("{mark} {title}"),
        Style::default().fg(header_fg).add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(Span::styled(
        truncate(command, inner_w),
        Style::default().fg(Color::DarkGray),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Faz  ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            phase.to_string(),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    // Basit ilerleme çubuğu (faz adına göre doluluk — yaklaşık).
    let fill = match phase {
        "Başlıyor" => 1,
        "Kaynak alınıyor" | "İndiriliyor" => 3,
        "Denetleniyor" => 4,
        "Derleniyor" => 6,
        "Kuruluyor" => 8,
        "Tamamlanıyor" => 9,
        "Tamamlandı" => 10,
        "Hata" => 10,
        _ => 5,
    };
    let bar_w = inner_w.saturating_sub(8).clamp(10, 40);
    let filled = (bar_w * fill) / 10;
    let bar = format!(
        "[{}{}]",
        "█".repeat(filled),
        "░".repeat(bar_w.saturating_sub(filled))
    );
    lines.push(Line::from(Span::styled(
        bar,
        Style::default().fg(if matches!(done, Some(Err(_))) {
            Color::Red
        } else {
            modal_accent()
        }),
    )));
    lines.push(Line::from(Span::styled(
        truncate(status_line, inner_w),
        Style::default().fg(Color::White),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!("── {} günlüğü ──", kind.title_prefix()),
        Style::default().fg(Color::DarkGray),
    )));

    // Kaydırılabilir günlük: alttan `log_scroll` satır yukarı.
    let log_rows = area.height.saturating_sub(12).max(3) as usize;
    let end = log.len().saturating_sub(log_scroll as usize);
    let start = end.saturating_sub(log_rows);
    if log.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (çıktı bekleniyor…)",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        for line in &log[start..end] {
            lines.push(Line::from(Span::styled(
                truncate(line, inner_w),
                Style::default().fg(Color::Gray),
            )));
        }
    }

    lines.push(Line::from(""));
    let footer = match done {
        None => "↑↓ günlük  ·  Esc arka plana al  ·  Nova içinde kalır",
        Some(Ok(_)) => "Enter / Esc — kapat",
        Some(Err(_)) => "Enter / Esc — kapat (ayrıntı günlükte)",
    };
    lines.push(Line::from(Span::styled(
        footer,
        Style::default().fg(modal_accent()),
    )));

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(header_fg))
        .title(" İlerleme ");
    let para = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(block);
    f.render_widget(para, area);
}

fn draw_store_installed_menu(f: &mut Frame, screen: Rect, name: &str, index: usize) {
    let plan = plan_store_installed_menu(screen, name, index);
    let inner = frame(f, plan.area, "Kurulu uygulama");
    plan.render(f, inner);
}

fn plan_store_installed_menu<'a>(screen: Rect, name: &str, index: usize) -> ModalPlan<'a> {
    let width = 56.min(screen.width.saturating_sub(MODAL_MARGIN * 2));
    let options = ["Kaldır / uninstall", "Güncelleme denetle (U)"];
    let mut rows = Rows::default();
    rows.push(Line::from(Span::styled(
        format!("'{name}' kurulu — ne yapılsın?"),
        Style::default()
            .fg(modal_accent())
            .add_modifier(Modifier::BOLD),
    )));
    rows.push(Line::from(""));
    for (i, label) in options.iter().enumerate() {
        let selected = i == index;
        rows.push_item(
            i,
            Line::from(Span::styled(
                format!("{} {label}", if selected { "▶" } else { " " }),
                if selected {
                    Style::default()
                        .fg(modal_accent_on())
                        .bg(modal_accent())
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::White)
                },
            )),
        );
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled(
        "↑↓ seç   Enter onayla   Esc vazgeç",
        Style::default().fg(Color::DarkGray),
    )));
    let area = modal_area(screen, width, rows.height());
    rows.plan(area, (index < options.len()).then_some(index), true)
}

/// Manuel / trust-D kurulum seçenekleri — Kurulu menüsü görsel dilinde.
fn draw_store_manual_menu(
    f: &mut Frame,
    screen: Rect,
    app: &App,
    name: &str,
    index: usize,
    options: &[crate::store::manual_options::ManualInstallOption],
) {
    let plan = plan_store_manual_menu(screen, app, name, index, options);
    let title = app.ui_lang().t(crate::i18n::Msg::StoreManualMenuTitle);
    f.render_widget(Clear, plan.area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(manual_menu_accent()))
        .title(format!(" {title} "));
    let inner = block.inner(plan.area);
    f.render_widget(block, plan.area);
    plan.render(f, inner);
}

/// Manuel kurulum menüsünün vurgu rengi (kutu ve seçili satır).
fn manual_menu_accent() -> Color {
    THEME.get().palette().warn
}

fn plan_store_manual_menu<'a>(
    screen: Rect,
    app: &App,
    name: &str,
    index: usize,
    options: &[crate::store::manual_options::ManualInstallOption],
) -> ModalPlan<'a> {
    let lang = app.ui_lang();
    let width = 82
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(48);
    let inner_w = width.saturating_sub(4) as usize;
    let accent = manual_menu_accent();
    let index = if options.is_empty() {
        0
    } else {
        index.min(options.len() - 1)
    };

    let mut rows = Rows::default();
    rows.push(Line::from(Span::styled(
        truncate(
            &format!(
                "'{name}' — {}",
                lang.t(crate::i18n::Msg::StoreManualNovaDoesNotInstall)
            ),
            inner_w,
        ),
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));
    rows.push(Line::from(Span::styled(
        "─".repeat(inner_w.min(48)),
        Style::default().fg(Color::DarkGray),
    )));

    if options.is_empty() {
        rows.push(Line::from(Span::styled(
            lang.t(crate::i18n::Msg::StoreManualEmpty),
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        for (i, opt) in options.iter().enumerate() {
            let selected = i == index;
            let mark = if selected { "▶" } else { " " };
            let label = format!("{mark} {}", opt.label);
            let hint = format!("  {}", opt.detail);
            let label_chars = label.chars().count();
            let hint_budget = inner_w.saturating_sub(label_chars);
            let hint = if hint_budget == 0 {
                String::new()
            } else {
                truncate(&hint, hint_budget)
            };
            if selected {
                rows.push_item(
                    i,
                    Line::from(vec![
                        Span::styled(
                            truncate(&label, inner_w),
                            Style::default()
                                .fg(modal_accent_on())
                                .bg(accent)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(hint, Style::default().fg(Color::DarkGray).bg(accent)),
                    ]),
                );
            } else {
                rows.push_item(
                    i,
                    Line::from(vec![
                        Span::styled(truncate(&label, inner_w), Style::default().fg(Color::White)),
                        Span::styled(hint, Style::default().fg(Color::DarkGray)),
                    ]),
                );
            }
        }
    }

    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled(
        lang.t(crate::i18n::Msg::StoreManualFooter),
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));

    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let height = rows.height().min(max_h.max(8));
    let area = modal_area(screen, width, height);
    let selected = (!options.is_empty()).then_some(index);
    rows.plan(area, selected, true)
}

/// Tek manuel komutun okunabilir gösterimi (Nova çalıştırmaz).
fn draw_store_manual_command(
    f: &mut Frame,
    screen: Rect,
    app: &App,
    name: &str,
    label: &str,
    command: &str,
    source_url: Option<&str>,
) {
    let lang = app.ui_lang();
    let width = 82
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(48);
    let inner_w = width.saturating_sub(4) as usize;
    let accent = Color::Yellow;
    let title = lang.t(crate::i18n::Msg::StoreManualCommandTitle);

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(Span::styled(
        truncate(&format!("'{name}' — {label}"), inner_w),
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(Span::styled(
        lang.t(crate::i18n::Msg::StoreManualNovaDoesNotInstall),
        Style::default().fg(Color::DarkGray),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        lang.t(crate::i18n::Msg::StoreManualCommandLabel),
        Style::default().fg(Color::DarkGray),
    )));
    for part in wrap_text_modal(command, inner_w) {
        lines.push(Line::from(Span::styled(
            part,
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )));
    }
    if let Some(url) = source_url {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            truncate(url, inner_w),
            Style::default().fg(Color::Blue),
        )));
    }
    lines.push(Line::from(""));
    let footer = if source_url.is_some() {
        lang.t(crate::i18n::Msg::StoreManualCommandFooterOpen)
    } else {
        lang.t(crate::i18n::Msg::StoreManualCommandFooterClose)
    };
    lines.push(Line::from(Span::styled(
        footer,
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));

    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let height = (lines.len() as u16).min(max_h.max(8));
    let area = modal_area(screen, width, height);
    f.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title(format!(" {title} "));
    let inner = block.inner(area);
    f.render_widget(block, area);
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// Modal içi basit kelime kaydırması (ui::wrap_text ile aynı fikir).
fn wrap_text_modal(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for raw in text.lines() {
        if raw.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        for ch in raw.chars() {
            if line.chars().count() >= width {
                out.push(std::mem::take(&mut line));
            }
            line.push(ch);
        }
        if !line.is_empty() || out.is_empty() {
            out.push(line);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Kurulu AI aracı aksiyon menüsü — Mağaza kurulum onayı boyut/görsel dili.
fn draw_tool_actions_menu(
    f: &mut Frame,
    screen: Rect,
    app: &App,
    tool_id: &str,
    name: &str,
    index: usize,
) {
    let plan = plan_tool_actions_menu(screen, app, tool_id, name, index);
    let title = app.ui_lang().t(crate::i18n::Msg::Actions);
    f.render_widget(Clear, plan.area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(modal_accent()))
        .title(format!(" {title} "));
    let inner = block.inner(plan.area);
    f.render_widget(block, plan.area);
    plan.render(f, inner);
}

fn plan_tool_actions_menu<'a>(
    screen: Rect,
    app: &App,
    tool_id: &str,
    name: &str,
    index: usize,
) -> ModalPlan<'a> {
    let width = 82
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(48);
    let inner_w = width.saturating_sub(4) as usize;
    let accent = modal_accent();

    let actions = app
        .catalog
        .get_by_id(tool_id)
        .map(|e| e.actions.as_slice())
        .unwrap_or(&[]);
    let index = if actions.is_empty() {
        0
    } else {
        index.min(actions.len() - 1)
    };

    let mut rows = Rows::default();
    rows.push(Line::from(Span::styled(
        truncate(&format!("'{name}' — ne yapılsın?"), inner_w),
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));
    rows.push(Line::from(Span::styled(
        "─".repeat(inner_w.min(48)),
        Style::default().fg(Color::DarkGray),
    )));

    if actions.is_empty() {
        rows.push(Line::from(Span::styled(
            "Aksiyon yok.",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        for (i, action) in actions.iter().enumerate() {
            let selected = i == index;
            let mark = if selected { "▶" } else { " " };
            let label = format!("{mark} {}", action.label);
            let hint = if action.args.is_empty() {
                String::new()
            } else {
                format!("  {}", action.args.join(" "))
            };
            let row_w = inner_w;
            let label_chars = label.chars().count();
            let hint_budget = row_w.saturating_sub(label_chars);
            let hint = if hint_budget == 0 {
                String::new()
            } else {
                truncate(&hint, hint_budget)
            };
            if selected {
                rows.push_item(
                    i,
                    Line::from(vec![
                        Span::styled(
                            truncate(&label, row_w),
                            Style::default()
                                .fg(modal_accent_on())
                                .bg(accent)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(hint, Style::default().fg(Color::DarkGray).bg(accent)),
                    ]),
                );
            } else {
                rows.push_item(
                    i,
                    Line::from(vec![
                        Span::styled(truncate(&label, row_w), Style::default().fg(Color::White)),
                        Span::styled(hint, Style::default().fg(Color::DarkGray)),
                    ]),
                );
            }
        }
    }

    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled(
        "↑↓ seç    Enter onaylar    Esc vazgeçer",
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));

    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let height = rows.height().min(max_h.max(8));
    let area = modal_area(screen, width, height);
    let selected = (!actions.is_empty()).then_some(index);
    rows.plan(area, selected, true)
}

/// İlk açılış seviye sorusu: üç seçenek, her birinin altında ne açılacağı.
fn draw_onboarding(f: &mut Frame, screen: Rect, app: &App, index: usize) {
    use crate::i18n::Msg;
    let plan = plan_onboarding(screen, app, index);
    let title = app.ui_lang().t(Msg::OnboardingTitle);
    f.render_widget(Clear, plan.area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(modal_accent()))
        .title(format!(" ◆ Nova · {title} "));
    let inner = block.inner(plan.area);
    f.render_widget(block, plan.area);
    plan.render(f, inner);
}

fn plan_onboarding<'a>(screen: Rect, app: &App, index: usize) -> ModalPlan<'a> {
    use crate::i18n::Msg;
    let lang = app.ui_lang();
    let width = 72
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(40);
    let inner_w = width.saturating_sub(4) as usize;
    let accent = modal_accent();
    let options = [
        (Msg::OnboardingNew, Msg::OnboardingNewHint, Color::Green),
        (Msg::OnboardingSome, Msg::OnboardingSomeHint, Color::Yellow),
        (
            Msg::OnboardingDaily,
            Msg::OnboardingDailyHint,
            Color::Magenta,
        ),
    ];
    let mut rows = Rows::default();
    rows.push(Line::from(Span::styled(
        truncate(lang.t(Msg::OnboardingQuestion), inner_w),
        Style::default().fg(Color::White),
    )));
    rows.push(Line::from(""));
    for (i, (label, hint, color)) in options.iter().enumerate() {
        let selected = i == index.min(options.len() - 1);
        let mark = if selected { "▶" } else { " " };
        let head = format!("{mark} {}  {}", i + 1, lang.t(*label));
        let head_style = if selected {
            Style::default()
                .fg(modal_accent_on())
                .bg(accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(*color).add_modifier(Modifier::BOLD)
        };
        let pad = inner_w.saturating_sub(head.chars().count());
        let head = if selected {
            format!("{head}{}", " ".repeat(pad))
        } else {
            head
        };
        // Açıklama satırı da seçeneğe aittir; aradaki boşluk değildir.
        rows.push_item(
            i,
            Line::from(Span::styled(truncate(&head, inner_w), head_style)),
        );
        rows.push_item(
            i,
            Line::from(Span::styled(
                truncate(&format!("     {}", lang.t(*hint)), inner_w),
                Style::default().fg(Color::DarkGray),
            )),
        );
        rows.push(Line::from(""));
    }
    rows.push(Line::from(Span::styled(
        truncate(lang.t(Msg::OnboardingKeys), inner_w),
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));

    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let height = rows.height().min(max_h.max(8));
    let area = modal_area(screen, width, height);
    rows.plan(area, Some(index.min(options.len() - 1)), false)
}

/// Güncelleme onayını ortalanmış panelde çizer (tam ekran kaplamaz).
fn draw_update_confirm(
    f: &mut Frame,
    screen: Rect,
    current: &Version,
    latest: &Version,
    release: &GitHubRelease,
) {
    let width = 64.min(screen.width.saturating_sub(MODAL_MARGIN * 2));
    let inner_w = width.saturating_sub(2) as usize;
    let mut lines: Vec<Line> = vec![
        Line::from(Span::styled(
            "Yeni sürümü kurmak üzeresiniz.",
            Style::default().fg(Color::White),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("Mevcut  ", Style::default().fg(Color::DarkGray)),
            Span::styled(current.to_string(), Style::default().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::styled("Yeni    ", Style::default().fg(Color::DarkGray)),
            Span::styled(latest.to_string(), Style::default().fg(Color::Green)),
        ]),
    ];
    if !release.body.trim().is_empty() {
        lines.push(Line::from(Span::styled(
            truncate(&release.body, inner_w),
            Style::default().fg(Color::Gray),
        )));
    }
    lines.push(Line::from(Span::styled(
        truncate(&release.html_url, inner_w),
        Style::default().fg(Color::Blue),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter kur  ·  Esc vazgeç",
        Style::default()
            .fg(modal_accent())
            .add_modifier(Modifier::BOLD),
    )));

    let area = modal_area(screen, width, lines.len() as u16);
    let inner = frame(f, area, "Güncelleme onayı");
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// Güncelleme denetimini ortalanmış panelde çizer (tam ekranı ele geçirmez).
fn draw_update_check(
    f: &mut Frame,
    screen: Rect,
    lang: crate::i18n::Language,
    status: &UpdateStatus,
    check: Option<&UpdateCheck>,
    error: Option<&str>,
) {
    let width = 66.min(screen.width.saturating_sub(MODAL_MARGIN * 2));
    let inner_w = width.saturating_sub(2) as usize;
    let mut lines: Vec<Line> = Vec::new();

    match status {
        UpdateStatus::Idle => {
            lines.push(Line::from(Span::styled(
                "Nova güncellemesi",
                Style::default()
                    .fg(modal_accent())
                    .add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "İki yol var; ikisi de burada kalır:",
                Style::default().fg(Color::White),
            )));
            lines.push(Line::from(Span::styled(
                "  Enter / U  —  GitHub Releases ikilisi",
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(Span::styled(
                "  G          —  repo main (cargo install --git)",
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
            if let Some(current) = current_version() {
                lines.push(Line::from(vec![
                    Span::styled("Şu an  ", Style::default().fg(Color::DarkGray)),
                    Span::styled(current.to_string(), Style::default().fg(Color::White)),
                ]));
            }
            lines.push(Line::from(Span::styled(
                "Esc ile kapatın; ana ekran yerinde kalır.",
                Style::default().fg(Color::DarkGray),
            )));
        }
        UpdateStatus::Checking => {
            lines.push(Line::from(Span::styled(
                "GitHub Releases kontrol ediliyor…",
                Style::default().fg(Color::Yellow),
            )));
            lines.push(Line::from(Span::styled(
                "Repo yolu için G’ye basabilirsiniz.",
                Style::default().fg(Color::DarkGray),
            )));
        }
        UpdateStatus::Done => match check {
            Some(UpdateCheck::UpToDate { current }) => {
                lines.push(Line::from(Span::styled(
                    "Releases’e göre güncelsiniz.",
                    Style::default().fg(Color::Green),
                )));
                lines.push(Line::from(vec![
                    Span::styled("Sürüm  ", Style::default().fg(Color::DarkGray)),
                    Span::styled(current.to_string(), Style::default().fg(Color::White)),
                ]));
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    "main’deki commit’ler için G (ağ + derleme).",
                    Style::default().fg(Color::DarkGray),
                )));
                lines.push(Line::from(Span::styled(
                    "Enter/U yeniden  ·  G repo  ·  Esc kapat",
                    Style::default().fg(modal_accent()),
                )));
            }
            Some(UpdateCheck::NoPublishedRelease { current }) => {
                lines.push(Line::from(Span::styled(
                    lang.t(Msg::ModalNoNovaBinary),
                    Style::default().fg(Color::Yellow),
                )));
                lines.push(Line::from(vec![
                    Span::styled("Çalışan  ", Style::default().fg(Color::DarkGray)),
                    Span::styled(current.to_string(), Style::default().fg(Color::White)),
                ]));
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    "Releases yolu kapalı; repo yolu açık.",
                    Style::default().fg(Color::Gray),
                )));
                lines.push(Line::from(Span::styled(
                    "G: cargo install --git … --branch main",
                    Style::default().fg(Color::Gray),
                )));
                lines.push(Line::from(Span::styled(
                    "Enter/U yeniden  ·  G repo  ·  Esc kapat",
                    Style::default().fg(modal_accent()),
                )));
            }
            Some(UpdateCheck::UpdateAvailable {
                current,
                latest,
                release,
            }) => {
                lines.push(Line::from(Span::styled(
                    "Yeni GitHub sürümü var.",
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                )));
                lines.push(Line::from(vec![
                    Span::styled("Mevcut  ", Style::default().fg(Color::DarkGray)),
                    Span::styled(current.to_string(), Style::default().fg(Color::White)),
                    Span::raw("  →  "),
                    Span::styled(latest.to_string(), Style::default().fg(Color::Green)),
                ]));
                if !release.body.trim().is_empty() {
                    lines.push(Line::from(Span::styled(
                        truncate(&release.body, inner_w),
                        Style::default().fg(Color::Gray),
                    )));
                }
                lines.push(Line::from(Span::styled(
                    truncate(&release.html_url, inner_w),
                    Style::default().fg(Color::Blue),
                )));
                if release.download_url.is_none() {
                    lines.push(Line::from(Span::styled(
                        "Uygun Linux ikilisi yok; Releases kurulumu yapılamaz.",
                        Style::default().fg(Color::Yellow),
                    )));
                }
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    "Enter onay  ·  G repo main  ·  Esc kapat",
                    Style::default()
                        .fg(modal_accent())
                        .add_modifier(Modifier::BOLD),
                )));
            }
            None => {
                lines.push(Line::from(Span::styled(
                    "Denetim sonucu yok.",
                    Style::default().fg(Color::Yellow),
                )));
                lines.push(Line::from(Span::styled(
                    "Enter/U denetle  ·  Esc kapat",
                    Style::default().fg(modal_accent()),
                )));
            }
            Some(UpdateCheck::Error(msg)) => {
                lines.push(Line::from(Span::styled(
                    truncate(&format!("Denetim hatası: {msg}"), inner_w),
                    Style::default().fg(Color::Red),
                )));
                lines.push(Line::from(Span::styled(
                    "Enter/U yeniden  ·  Esc kapat",
                    Style::default().fg(modal_accent()),
                )));
            }
        },
    }

    if let Some(err) = error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            truncate(&format!("Hata: {err}"), inner_w),
            Style::default().fg(Color::Red),
        )));
    }

    let area = modal_area(screen, width, lines.len() as u16);
    let inner = frame(f, area, "Güncelle");
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// Mevcut sürümü `CARGO_PKG_VERSION`'dan döner.
fn current_version() -> Option<Version> {
    Version::parse(env!("CARGO_PKG_VERSION")).ok()
}

/// Dosya seçici ekranını çizer: mevcut dizin, dosya/dizin listesi ve ipuç çubuğu.
fn draw_file_picker(f: &mut Frame, area: Rect, state: &FilePickerState) {
    // Tam ekran pencere: alttaki ana ekran silinir, yoksa satır aralarından görünür.
    f.render_widget(Clear, area);
    let inner_w = area.width.saturating_sub(2) as usize;
    let items: Vec<ListItem> = state
        .entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let style = if i == state.selected {
                Style::default()
                    .bg(modal_accent())
                    .fg(modal_accent_on())
                    .add_modifier(Modifier::BOLD)
            } else if entry.is_dir {
                Style::default().fg(modal_accent())
            } else {
                Style::default()
            };
            // Seçim işaretini (▶) liste kendisi koyar; satır ikincisini eklemez.
            let marker = if entry.is_dir { "📁 " } else { "📄 " };
            let name = truncate(
                &format!("{marker}{}", entry.name),
                inner_w.saturating_sub(2),
            );
            ListItem::new(Line::from(Span::styled(name, style)))
        })
        .collect();

    let title = format!(
        " {} ({}) ",
        truncate(
            &state.current_dir.to_string_lossy(),
            area.width.saturating_sub(10) as usize,
        ),
        state.entries.len()
    );

    // İpucu alt kenarda: üstteki başlık (geçerli klasör, öğe sayısı) görünür kalır.
    let hint = "↑↓: gezin   ←/h: yukarı   →/l: gir   Enter: seç   Esc: kapat";
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(modal_accent()))
                .title(title)
                .title_bottom(Line::from(Span::styled(
                    hint,
                    Style::default().fg(Color::DarkGray),
                ))),
        )
        .highlight_style(
            Style::default()
                .bg(modal_accent())
                .fg(modal_accent_on())
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");
    let mut state_list = ListState::default();
    if !state.entries.is_empty() {
        state_list.select(Some(state.selected));
    }
    f.render_stateful_widget(list, area, &mut state_list);

    // Okunamayan klasörde liste boştur; hata listenin ilk satırında görünür.
    if let Some(err) = &state.error {
        let inner = Block::default().borders(Borders::ALL).inner(area);
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!("Hata: {err}"),
                Style::default().fg(Color::Red),
            ))),
            Rect {
                height: inner.height.min(1),
                ..inner
            },
        );
    }
}

/// Kutuyu temizleyip kenarlıkla çizer.
fn frame(f: &mut Frame, area: Rect, title: &str) -> Rect {
    let block = Block::default()
        .title(format!(" {title} "))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(modal_accent()));
    let inner = block.inner(area);
    f.render_widget(Clear, area);
    f.render_widget(block, area);
    inner
}

/// Sarmalanmış metnin kaplayacağı satır sayısı.
fn wrapped_lines(text: &str, width: u16) -> u16 {
    let width = width.max(1) as usize;
    let mut lines = 0u16;
    for raw in text.lines() {
        let n = raw.chars().count();
        lines += n.max(1).div_ceil(width) as u16;
    }
    lines.max(1)
}

fn draw_confirm(f: &mut Frame, screen: Rect, question: &str, action: &ConfirmAction) {
    let store_ops = matches!(
        action,
        ConfirmAction::InstallStoreApp { .. }
            | ConfirmAction::UpdateStoreApp { .. }
            | ConfirmAction::UpdateAllStoreApps { .. }
            | ConfirmAction::UninstallStoreApp { .. }
            | ConfirmAction::TryStoreApp { .. }
    );
    if store_ops && question.contains('\n') {
        draw_store_confirm(f, screen, question, action);
        return;
    }

    let width = 62.min(screen.width.saturating_sub(MODAL_MARGIN * 2));
    let inner_w = width.saturating_sub(2);
    let hint = "Enter: onayla   Esc: vazgeç";
    let content_lines = wrapped_lines(question, inner_w);
    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let lines = (content_lines + 2).min(max_h.max(4));
    let area = modal_area(screen, width, lines);
    let inner = frame(f, area, "Onay gerekli");
    let mut text = vec![Line::from(Span::styled(
        question.to_string(),
        Style::default().fg(Color::Yellow),
    ))];
    text.push(Line::from(""));
    text.push(Line::from(Span::styled(
        hint,
        Style::default()
            .fg(modal_accent())
            .add_modifier(Modifier::BOLD),
    )));
    f.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), inner);
}

/// Mağaza kurulum / güncelleme / kaldırma onayını yapılandırılmış çizer.
fn draw_store_confirm(f: &mut Frame, screen: Rect, question: &str, action: &ConfirmAction) {
    let width = 82
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(48);
    let inner_w = width.saturating_sub(4) as usize;

    let (title, accent) = match action {
        ConfirmAction::InstallStoreApp { .. } => ("Kurulum onayı", modal_accent()),
        ConfirmAction::UpdateStoreApp { .. } => ("Güncelleme onayı", Color::Yellow),
        ConfirmAction::UpdateAllStoreApps { .. } => ("Toplu güncelleme onayı", Color::Yellow),
        ConfirmAction::UninstallStoreApp { .. } => ("Kaldırma onayı", Color::Red),
        ConfirmAction::TryStoreApp { .. } => ("Kurmadan dene", Color::Green),
        _ => ("Onay gerekli", modal_accent()),
    };

    let mut lines: Vec<Line> = Vec::new();
    let raw_lines: Vec<&str> = question.lines().collect();
    let mut idx = 0usize;

    // İlk satır: başlık sorusu.
    if let Some(head) = raw_lines.first() {
        lines.push(Line::from(Span::styled(
            truncate(head, inner_w),
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(Span::styled(
            "─".repeat(inner_w.min(48)),
            Style::default().fg(Color::DarkGray),
        )));
        idx = 1;
    }

    // Orta satırlar: "Etiket: değer" → iki renkli; aksi hâlde soluk gövde.
    let hint_prefixes = ["Enter ", "Enter:", "Esc "];
    while idx < raw_lines.len() {
        let line = raw_lines[idx];
        idx += 1;
        if line.is_empty() {
            lines.push(Line::from(""));
            continue;
        }
        if hint_prefixes.iter().any(|p| line.starts_with(p)) {
            // Son ipucu satırı aşağıda yeniden eklenir.
            continue;
        }
        if let Some((label, value)) = line.split_once(": ") {
            let warn = label.eq_ignore_ascii_case("sudo?")
                || label.eq_ignore_ascii_case("Üçüncü taraf")
                || label.eq_ignore_ascii_case("Ucuncu taraf");
            let value_style = if warn {
                Style::default().fg(Color::Yellow)
            } else if label.eq_ignore_ascii_case("Komut") {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else if label.eq_ignore_ascii_case("Güven") || label.eq_ignore_ascii_case("Guven") {
                Style::default().fg(Color::Green)
            } else {
                Style::default().fg(Color::White)
            };
            lines.push(Line::from(vec![
                Span::styled(format!("{label}: "), Style::default().fg(Color::DarkGray)),
                Span::styled(
                    truncate(value, inner_w.saturating_sub(label.chars().count() + 2)),
                    value_style,
                ),
            ]));
        } else {
            lines.push(Line::from(Span::styled(
                truncate(line, inner_w),
                Style::default().fg(Color::Gray),
            )));
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter onaylar    Esc vazgeçer",
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));

    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let height = (lines.len() as u16).min(max_h.max(8));
    let area = modal_area(screen, width, height);
    // Kenarlık + başlık.
    f.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title(format!(" {title} "));
    let inner = block.inner(area);
    f.render_widget(block, area);
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn draw_form(f: &mut Frame, screen: Rect, form: &ToolForm, lang: crate::i18n::Language) {
    let plan = plan_form(screen, form, lang);
    let inner = frame(f, plan.area, "Yeni özel araç");
    plan.render(f, inner);
}

fn plan_form<'a>(screen: Rect, form: &ToolForm, lang: crate::i18n::Language) -> ModalPlan<'a> {
    let width = 62.min(screen.width.saturating_sub(MODAL_MARGIN * 2));
    let inner_w = width.saturating_sub(2);
    let mut rows = Rows::default();
    for (i, field) in FIELD_ORDER.iter().enumerate() {
        let focused = i == form.focus;
        let label_style = if focused {
            Style::default()
                .fg(modal_accent())
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        };
        let marker = if focused { "> " } else { "  " };
        let field_label = field.label_for(lang);
        let value = match field {
            Field::Category => format!("‹ {} ›", lang.catalog_category(form.category())),
            Field::LaunchKind => format!("‹ {} ›", form.launch_kind.label()),
            _ => {
                let text = match field {
                    Field::Name => &form.name,
                    Field::Description => &form.description,
                    Field::Executable => &form.executable,
                    Field::Args => &form.args,
                    Field::WorkingDir => &form.working_dir,
                    Field::Category | Field::LaunchKind => unreachable!(),
                };
                if text.is_empty() && !focused {
                    "(boş)".to_string()
                } else {
                    text.clone()
                }
            }
        };
        rows.push_item(
            i,
            Line::from(vec![
                Span::styled(format!("{marker}{field_label}: "), label_style),
                Span::styled(
                    truncate(
                        &value,
                        inner_w.saturating_sub(field_label.chars().count() as u16 + 4) as usize,
                    ),
                    if focused {
                        Style::default().fg(Color::White)
                    } else {
                        Style::default().fg(Color::DarkGray)
                    },
                ),
            ]),
        );
        // Hata satırı alanına aittir: tıklanınca o alana odaklanılır.
        if let Some(err) = &form.errors[i] {
            rows.push_item(
                i,
                Line::from(Span::styled(
                    format!("   ✗ {}", truncate(err, inner_w.saturating_sub(6) as usize)),
                    Style::default().fg(Color::Red),
                )),
            );
        }
    }
    rows.push(Line::from(""));
    let hint = if form.focused_field().is_picker() {
        "←→: seç   Tab/↑↓: alan   Enter: denetle   Esc: iptal"
    } else {
        "Tab/↑↓: alan   Enter: denetle   Esc: iptal"
    };
    rows.push(Line::from(Span::styled(
        hint,
        Style::default().fg(Color::DarkGray),
    )));
    rows.push(Line::from(Span::styled(
        "Kabuk yok: argümanlar ayrı ve olduğu gibi aktarılır.",
        Style::default().fg(Color::DarkGray),
    )));
    rows.push(Line::from(Span::styled(
        "Program senin yetkilerinle çalışır; Nova güvenliğini doğrulamaz.",
        Style::default().fg(Color::DarkGray),
    )));
    let area = modal_area(screen, width, rows.height());
    rows.plan(area, Some(form.focus), true)
}

fn draw_review(
    f: &mut Frame,
    screen: Rect,
    valid: &crate::app::form::ValidTool,
    lang: crate::i18n::Language,
) {
    let width = 64.min(screen.width.saturating_sub(MODAL_MARGIN * 2));
    let inner_w = width.saturating_sub(2);
    let mut lines = Vec::new();
    for (key, value) in crate::app::form::review_lines(valid, lang) {
        lines.push(Line::from(vec![
            Span::styled(format!("{key}: "), Style::default().fg(Color::Gray)),
            Span::styled(
                truncate(
                    &value,
                    inner_w.saturating_sub(key.chars().count() as u16 + 3) as usize,
                ),
                Style::default().fg(Color::White),
            ),
        ]));
    }
    lines.push(Line::from(Span::styled(
        "Kaydetme state.toml'a yazılır.",
        Style::default().fg(Color::DarkGray),
    )));
    lines.push(Line::from(Span::styled(
        "Nova programı kurmaz veya güvenliğini doğrulamaz.",
        Style::default().fg(Color::Yellow),
    )));
    lines.push(Line::from(Span::styled(
        "Kabuk yok; argümanlar ayrı aktarılır.",
        Style::default().fg(Color::DarkGray),
    )));
    lines.push(Line::from(Span::styled(
        "Program senin kullanıcı yetkilerinle çalışır.",
        Style::default().fg(Color::Yellow),
    )));
    lines.push(Line::from(Span::styled(
        "Enter: kaydet   Esc: forma dön",
        Style::default()
            .fg(modal_accent())
            .add_modifier(Modifier::BOLD),
    )));
    let area = modal_area(screen, width, lines.len() as u16);
    let inner = frame(f, area, "Gözden geçir");
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn draw_picker(f: &mut Frame, screen: Rect, app: &App, index: usize) {
    let plan = plan_picker(screen, app, index);
    let inner = frame(f, plan.area, "Proje dizinleri");
    plan.render(f, inner);
}

fn plan_picker<'a>(screen: Rect, app: &App, index: usize) -> ModalPlan<'a> {
    let width = 60.min(screen.width.saturating_sub(MODAL_MARGIN * 2));
    let inner_w = width.saturating_sub(2);
    let dirs = app.state.project_dirs();
    let mut rows = Rows::default();
    if dirs.is_empty() {
        rows.push(Line::from(Span::styled(
            "Kayıtlı proje dizini yok. 'A' ile ekleyebilirsin.",
            Style::default().fg(Color::Yellow),
        )));
    }
    for (i, dir) in dirs.iter().enumerate() {
        let active = app.state.active_project.as_deref() == Some(dir.as_path());
        let exists = dir.exists();
        let marker = if i == index { "> " } else { "  " };
        let mark = if active { "● " } else { "  " };
        let missing = if exists { "" } else { "  (dizin yok)" };
        let style = if !exists {
            Style::default().fg(Color::Red)
        } else if i == index {
            Style::default()
                .fg(modal_accent())
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        };
        rows.push_item(
            i,
            Line::from(Span::styled(
                format!(
                    "{marker}{mark}{}{missing}",
                    truncate(
                        &dir.display().to_string(),
                        inner_w.saturating_sub(6) as usize
                    )
                ),
                style,
            )),
        );
    }
    if let Some(active) = &app.state.active_project {
        rows.push(Line::from(""));
        rows.push(Line::from(Span::styled(
            format!(
                "Etkin: {} (yalnızca bu oturum)",
                truncate(
                    &active.display().to_string(),
                    inner_w.saturating_sub(18) as usize
                )
            ),
            Style::default().fg(Color::Green),
        )));
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled(
        "↑↓: seç   Enter: etkin yap   A: ekle   D: listeden çıkar   Esc: kapat",
        Style::default().fg(Color::DarkGray),
    )));
    let area = modal_area(screen, width, rows.height());
    rows.plan(area, (index < dirs.len()).then_some(index), true)
}

fn draw_project_add(f: &mut Frame, screen: Rect, input: &str, error: Option<&str>) {
    let width = 58.min(screen.width.saturating_sub(MODAL_MARGIN * 2));
    let inner_w = width.saturating_sub(2);
    let mut lines = vec![Line::from(vec![
        Span::styled("Yol: ", Style::default().fg(Color::Gray)),
        Span::styled(input.to_string(), Style::default().fg(Color::White)),
        Span::styled("▏", Style::default().fg(modal_accent())),
    ])];
    if let Some(err) = error {
        lines.push(Line::from(Span::styled(
            format!("✗ {}", truncate(err, inner_w.saturating_sub(4) as usize)),
            Style::default().fg(Color::Red),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Girilen dizin var olmalı; Nova dosya sistemi oluşturmaz.",
        Style::default().fg(Color::DarkGray),
    )));
    lines.push(Line::from(Span::styled(
        "Enter: ekle   Esc: geri",
        Style::default().fg(Color::DarkGray),
    )));
    let area = modal_area(screen, width, lines.len() as u16);
    let inner = frame(f, area, "Proje dizini ekle");
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn draw_checklist_target_picker(f: &mut Frame, screen: Rect, app: &App, index: usize) {
    use crate::i18n::Msg;
    let plan = plan_checklist_target_picker(screen, app, index);
    let inner = frame(
        f,
        plan.area,
        app.ui_lang().t(Msg::CommandsChecklistTargetTitle),
    );
    plan.render(f, inner);
}

fn plan_checklist_target_picker<'a>(screen: Rect, app: &App, index: usize) -> ModalPlan<'a> {
    use crate::i18n::Msg;
    let lang = app.ui_lang();
    let width = 60.min(screen.width.saturating_sub(MODAL_MARGIN * 2));
    let inner_w = width.saturating_sub(2);
    let targets = app.state.checklist_targets();
    let mut rows = Rows::default();
    if targets.is_empty() {
        rows.push(Line::from(Span::styled(
            lang.t(Msg::CommandsChecklistTargetEmpty),
            Style::default().fg(Color::Yellow),
        )));
    }
    for (i, target) in targets.iter().enumerate() {
        let active = target.id == app.checklist_target;
        let marker = if i == index { "> " } else { "  " };
        let mark = if active { "● " } else { "  " };
        let label = if target.id == crate::commands::CHECKLIST_DEFAULT_TARGET
            && crate::commands::is_default_checklist_target_name(&target.name)
        {
            lang.t(Msg::CommandsChecklistTargetThisDevice).to_string()
        } else {
            target.name.clone()
        };
        let style = if i == index {
            Style::default()
                .fg(modal_accent())
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        };
        rows.push_item(
            i,
            Line::from(Span::styled(
                format!(
                    "{marker}{mark}{}",
                    truncate(&label, inner_w.saturating_sub(6) as usize)
                ),
                style,
            )),
        );
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled(
        format!(
            "{}: {}",
            lang.t(Msg::CommandsChecklistTargetActive),
            truncate(
                &app.checklist_target_display_name(),
                inner_w.saturating_sub(18) as usize
            )
        ),
        Style::default().fg(Color::Green),
    )));
    rows.push(Line::from(Span::styled(
        lang.t(Msg::CommandsChecklistTargetPrivacy).to_string(),
        Style::default().fg(Color::DarkGray),
    )));
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled(
        lang.t(Msg::CommandsChecklistTargetHint).to_string(),
        Style::default().fg(Color::DarkGray),
    )));
    let area = modal_area(screen, width, rows.height());
    rows.plan(area, (index < targets.len()).then_some(index), true)
}

fn draw_checklist_target_add(
    f: &mut Frame,
    screen: Rect,
    app: &App,
    input: &str,
    error: Option<&str>,
) {
    use crate::i18n::Msg;
    let lang = app.ui_lang();
    let width = 58.min(screen.width.saturating_sub(MODAL_MARGIN * 2));
    let inner_w = width.saturating_sub(2);
    let mut lines = vec![Line::from(vec![
        Span::styled(
            format!("{}: ", lang.t(Msg::CommandsChecklistTargetNameField)),
            Style::default().fg(Color::Gray),
        ),
        Span::styled(input.to_string(), Style::default().fg(Color::White)),
        Span::styled("▏", Style::default().fg(modal_accent())),
    ])];
    if let Some(err) = error {
        lines.push(Line::from(Span::styled(
            format!("✗ {}", truncate(err, inner_w.saturating_sub(4) as usize)),
            Style::default().fg(Color::Red),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        lang.t(Msg::CommandsChecklistTargetAddHint).to_string(),
        Style::default().fg(Color::DarkGray),
    )));
    lines.push(Line::from(Span::styled(
        lang.t(Msg::CommandsChecklistTargetPrivacy).to_string(),
        Style::default().fg(Color::Yellow),
    )));
    lines.push(Line::from(Span::styled(
        "Enter: ekle   Esc: geri",
        Style::default().fg(Color::DarkGray),
    )));
    let area = modal_area(screen, width, lines.len() as u16);
    let inner = frame(f, area, lang.t(Msg::CommandsChecklistTargetAddTitle));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn draw_history(f: &mut Frame, screen: Rect, app: &App) {
    let plan = plan_history(screen, app);
    let inner = frame(f, plan.area, "Favoriler ve geçmiş");
    plan.render(f, inner);
}

fn plan_history<'a>(screen: Rect, app: &App) -> ModalPlan<'a> {
    use crate::app::hub::QuickItem;
    let width = 72
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(40);
    let inner_w = width.saturating_sub(4) as usize;
    let accent = modal_accent();
    let items = app.quick_access_items();
    let selected = app.quick_access_index.min(items.len().saturating_sub(1));
    let mut rows = Rows::default();
    if items.is_empty() {
        rows.push(Line::from(Span::styled(
            "Henüz favori ya da son kullanılan araç yok.",
            Style::default().fg(Color::DarkGray),
        )));
        rows.push(Line::from(Span::styled(
            "Araçlarım'da f ile aracı, Komutlar'da f ile komutu favorile.",
            Style::default().fg(Color::DarkGray),
        )));
    }
    let mut last_section = "";
    for (i, item) in items.iter().enumerate() {
        let (section, mark, color) = match item {
            QuickItem::FavoriteTool { .. } => ("★ FAVORİ ARAÇLAR", "★", Color::Yellow),
            QuickItem::FavoriteCommand { .. } => ("★ FAVORİ KOMUTLAR", "$", Color::Magenta),
            QuickItem::Recent { .. } => ("SON KULLANILANLAR", "•", Color::Cyan),
        };
        if section != last_section {
            if !last_section.is_empty() {
                rows.push(Line::from(""));
            }
            rows.push(Line::from(Span::styled(
                section,
                Style::default().fg(accent).add_modifier(Modifier::BOLD),
            )));
            last_section = section;
        }
        let hint = match item {
            QuickItem::FavoriteTool { .. } => "Enter başlat".to_string(),
            QuickItem::FavoriteCommand { .. } => "Enter komut kartı".to_string(),
            QuickItem::Recent { at, .. } => {
                format!(
                    "{} · Enter başlat",
                    relative_time(*at, crate::app::now_secs())
                )
            }
        };
        let head = format!(
            "{} {} {}",
            if i == selected { "▶" } else { " " },
            mark,
            item.name()
        );
        let pad = inner_w.saturating_sub(head.chars().count() + hint.chars().count());
        if i == selected {
            rows.push_item(
                i,
                Line::from(vec![Span::styled(
                    truncate(&format!("{head}{}{hint}", " ".repeat(pad)), inner_w),
                    Style::default()
                        .fg(modal_accent_on())
                        .bg(accent)
                        .add_modifier(Modifier::BOLD),
                )]),
            );
        } else {
            rows.push_item(
                i,
                Line::from(vec![
                    Span::styled(head, Style::default().fg(color)),
                    Span::styled(
                        format!("{}{hint}", " ".repeat(pad)),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]),
            );
        }
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled(
        truncate("↑↓ seç   Enter aç   X geçmişi temizle   Esc kapat", inner_w),
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));
    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let area = modal_area(screen, width, rows.height().min(max_h.max(6)));
    rows.plan(area, (!items.is_empty()).then_some(selected), false)
}

/// Güncelleme merkezi: bekleyen güncellemeler, Enter → onay (komut görünür).
fn draw_store_profiles(f: &mut Frame, screen: Rect, app: &App, index: usize) {
    let plan = plan_store_profiles(screen, app, index);
    let inner = frame(f, plan.area, "Hazır araç takımları");
    plan.render(f, inner);
}

fn plan_store_profiles<'a>(screen: Rect, app: &App, index: usize) -> ModalPlan<'a> {
    let width = 84
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(44);
    let inner_w = width.saturating_sub(4) as usize;
    let accent = modal_accent();
    let profiles = app.store.profiles();
    let selected = index.min(profiles.len().saturating_sub(1));
    let mut rows = Rows::default();
    rows.push(Line::from(Span::styled(
        "Bir takım seç: eksik araçları tek onayla sırayla kurar.",
        Style::default().fg(Color::DarkGray),
    )));
    rows.push(Line::from(""));
    for (i, profile) in profiles.iter().enumerate() {
        let (installed, to_install, manual) = app.store_profile_plan(profile);
        let total = installed.len() + to_install.len() + manual.len();
        let status = if to_install.is_empty() && manual.is_empty() {
            "✓ hepsi kurulu".to_string()
        } else {
            format!("{}/{total} kurulu", installed.len())
        };
        let head = format!("{} {}", if i == selected { "▶" } else { " " }, profile.name);
        let pad = inner_w.saturating_sub(head.chars().count() + status.chars().count());
        // Seçili takımın açıklama ve içerik satırları da o takıma aittir.
        if i == selected {
            rows.push_item(
                i,
                Line::from(Span::styled(
                    truncate(&format!("{head}{}{status}", " ".repeat(pad)), inner_w),
                    Style::default()
                        .fg(modal_accent_on())
                        .bg(accent)
                        .add_modifier(Modifier::BOLD),
                )),
            );
            rows.push_item(
                i,
                Line::from(Span::styled(
                    truncate(&format!("    {}", profile.description), inner_w),
                    Style::default().fg(Color::White),
                )),
            );
            let names: Vec<String> = profile
                .apps
                .iter()
                .filter_map(|id| app.store.get_by_id(id))
                .map(|e| {
                    if installed.iter().any(|x| x.id == e.id) {
                        format!("✓{}", e.name)
                    } else {
                        e.name.clone()
                    }
                })
                .collect();
            rows.push_item(
                i,
                Line::from(Span::styled(
                    truncate(&format!("    {}", names.join(" · ")), inner_w),
                    Style::default().fg(Color::DarkGray),
                )),
            );
        } else {
            rows.push_item(
                i,
                Line::from(vec![
                    Span::styled(head, Style::default().fg(Color::White)),
                    Span::styled(
                        format!("{}{status}", " ".repeat(pad)),
                        Style::default().fg(if status.starts_with('✓') {
                            Color::Green
                        } else {
                            Color::DarkGray
                        }),
                    ),
                ]),
            );
        }
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled(
        truncate(
            "↑↓ seç   Enter eksikleri kur (onay ister)   Esc kapat",
            inner_w,
        ),
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));
    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let area = modal_area(screen, width, rows.height().min(max_h.max(6)));
    rows.plan(area, (!profiles.is_empty()).then_some(selected), false)
}

fn draw_palette(f: &mut Frame, screen: Rect, app: &App, query: &str, index: usize) {
    let plan = plan_palette(screen, app, query, index);
    let inner = frame(
        f,
        plan.area,
        app.ui_lang().t(crate::i18n::Msg::PaletteTitle),
    );
    plan.render(f, inner);
}

/// Komut paleti: üstte sorgu, altında seçime göre kaydırılan sonuçlar.
///
/// Sonuç satırları, `palette_items` sırasındaki dizinleriyle eklenir; fare
/// tıklaması aynı plandan eşlenir.
fn plan_palette<'a>(screen: Rect, app: &App, query: &str, index: usize) -> ModalPlan<'a> {
    use crate::i18n::Msg;
    let lang = app.ui_lang();
    let width = MODAL_MAX_WIDTH
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(30);
    let inner_w = width.saturating_sub(2) as usize;
    let accent = modal_accent();
    let items = app.palette_items(query);
    let selected = index.min(items.len().saturating_sub(1));

    let mut rows = Rows::default();
    rows.push(Line::from(vec![
        Span::styled(
            "› ",
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            truncate(&format!("{query}▏"), inner_w.saturating_sub(2)),
            Style::default().fg(Color::White),
        ),
    ]));
    rows.push(Line::from(""));

    // Sorgu, boşluk, boşluk ve ipucu satırları dışında kalan yükseklik.
    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let budget = usize::from(max_h.saturating_sub(4)).clamp(1, 16);
    if items.is_empty() {
        rows.push(Line::from(Span::styled(
            lang.t(Msg::PaletteEmpty),
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        let start = (selected + 1).saturating_sub(budget);
        let kind_w = items
            .iter()
            .map(|i| i.kind.label(lang).chars().count())
            .max()
            .unwrap_or(0)
            .min(16);
        for (i, item) in items.iter().enumerate().skip(start).take(budget) {
            let marker = if i == selected { "▶" } else { " " };
            let kind = truncate(item.kind.label(lang), kind_w);
            let head = format!(
                "{marker} {kind}{}  {}",
                " ".repeat(kind_w.saturating_sub(kind.chars().count())),
                item.name
            );
            let detail_w = inner_w.saturating_sub(head.chars().count() + 3);
            let detail = if detail_w >= 6 && !item.detail.is_empty() {
                format!("   {}", truncate(&item.detail, detail_w))
            } else {
                String::new()
            };
            let line = if i == selected {
                Line::from(Span::styled(
                    truncate(&format!("{head}{detail}"), inner_w),
                    Style::default()
                        .fg(modal_accent_on())
                        .bg(accent)
                        .add_modifier(Modifier::BOLD),
                ))
            } else {
                Line::from(vec![
                    Span::styled(truncate(&head, inner_w), Style::default().fg(Color::White)),
                    Span::styled(detail, Style::default().fg(Color::DarkGray)),
                ])
            };
            rows.push_item(i, line);
        }
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled(
        truncate(lang.t(Msg::PaletteHint), inner_w),
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));
    let area = modal_area(screen, width, rows.height().min(max_h.max(5)));
    rows.plan(area, (!items.is_empty()).then_some(selected), false)
}

fn draw_updates(f: &mut Frame, screen: Rect, app: &App, index: usize) {
    let plan = plan_updates(screen, app, index);
    let inner = frame(f, plan.area, "Güncellemeler");
    plan.render(f, inner);
}

fn plan_updates<'a>(screen: Rect, app: &App, index: usize) -> ModalPlan<'a> {
    let width = 84
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(44);
    let inner_w = width.saturating_sub(4) as usize;
    let accent = modal_accent();
    let items = app.update_center_items();
    let selected = index.min(items.len().saturating_sub(1));
    let mut rows = Rows::default();
    if app.update_check_running() {
        rows.push(Line::from(Span::styled(
            "⟳ Sürümler ve paket yöneticisi güncellemeleri denetleniyor…",
            Style::default().fg(Color::Yellow),
        )));
        rows.push(Line::from(""));
    }
    if items.is_empty() {
        let msg = if app.update_check_running() {
            "Sonuç gelince liste burada görünür."
        } else if app.update_check_never_ran() {
            "Henüz denetlenmedi. U ile denetle."
        } else {
            "✓ Kurulu uygulamaların hepsi güncel."
        };
        rows.push(Line::from(Span::styled(
            msg,
            Style::default().fg(if msg.starts_with('✓') {
                Color::Green
            } else {
                Color::DarkGray
            }),
        )));
    } else {
        rows.push(Line::from(Span::styled(
            format!("{} güncelleme bekliyor", items.len()),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )));
        rows.push(Line::from(""));
        for (i, item) in items.iter().enumerate() {
            let change = if item.via_pm {
                format!("{} ile", item.to)
            } else if item.from.is_empty() {
                format!("→ {}", item.to)
            } else {
                format!("{} → {}", item.from, item.to)
            };
            let head = format!("{} ↑ {}", if i == selected { "▶" } else { " " }, item.name);
            let pad = inner_w.saturating_sub(head.chars().count() + change.chars().count());
            // Seçili güncellemenin komut satırı da ona aittir.
            if i == selected {
                rows.push_item(
                    i,
                    Line::from(Span::styled(
                        truncate(&format!("{head}{}{change}", " ".repeat(pad)), inner_w),
                        Style::default()
                            .fg(modal_accent_on())
                            .bg(accent)
                            .add_modifier(Modifier::BOLD),
                    )),
                );
                rows.push_item(
                    i,
                    Line::from(Span::styled(
                        truncate(&format!("    {}", item.command), inner_w),
                        Style::default().fg(Color::DarkGray),
                    )),
                );
            } else {
                rows.push_item(
                    i,
                    Line::from(vec![
                        Span::styled(head, Style::default().fg(Color::White)),
                        Span::styled(
                            format!("{}{change}", " ".repeat(pad)),
                            Style::default().fg(Color::Green),
                        ),
                    ]),
                );
            }
        }
    }
    if !app.store_check_errors.is_empty() {
        rows.push(Line::from(""));
        rows.push(Line::from(Span::styled(
            format!(
                "{} uygulama denetlenemedi (ağ / hız sınırı).",
                app.store_check_errors.len()
            ),
            Style::default().fg(Color::DarkGray),
        )));
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled(
        truncate(
            if items.is_empty() {
                "U yeniden denetle   Esc kapat"
            } else {
                "↑↓ seç   Enter güncelle   A hepsini güncelle   U yeniden denetle   Esc kapat"
            },
            inner_w,
        ),
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));
    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let area = modal_area(screen, width, rows.height().min(max_h.max(6)));
    rows.plan(area, (!items.is_empty()).then_some(selected), false)
}

/// Gelişmiş ayarlar penceresinin alan değerleri (çizim sırasıyla).
struct SettingsValues<'v> {
    preferred_terminal: &'v str,
    default_working_dir: &'v str,
    theme: &'v str,
    default_ai_tool: &'v str,
    default_image_app: &'v str,
    default_video_app: &'v str,
    language: &'v str,
}

fn draw_settings(
    f: &mut Frame,
    screen: Rect,
    app: &App,
    values: SettingsValues<'_>,
    focus: usize,
    error: Option<&str>,
) {
    let plan = plan_settings(screen, app, values, focus, error);
    let inner = frame(f, plan.area, app.ui_lang().t(crate::i18n::Msg::Settings));
    plan.render(f, inner);
}

fn plan_settings<'a>(
    screen: Rect,
    app: &App,
    values: SettingsValues<'_>,
    focus: usize,
    error: Option<&str>,
) -> ModalPlan<'a> {
    use crate::i18n::{Language, Msg};
    let SettingsValues {
        preferred_terminal,
        default_working_dir,
        theme,
        default_ai_tool,
        default_image_app,
        default_video_app,
        language,
    } = values;
    let lang = app.ui_lang();
    let width = 68.min(screen.width.saturating_sub(MODAL_MARGIN * 2));
    let inner_w = width.saturating_sub(2) as usize;
    let lang_value = {
        let parsed = Language::parse(language);
        format!("{} ({})", parsed.native_name(), parsed.id())
    };
    let mut rows = Rows::default();
    for (index, (label, value)) in [
        (lang.t(Msg::AdvTerminal), preferred_terminal),
        (
            lang.t(Msg::AdvWorkdir),
            if default_working_dir.is_empty() {
                lang.t(Msg::AdvEmptyHome)
            } else {
                default_working_dir
            },
        ),
        (
            lang.t(Msg::AdvTheme),
            if theme.is_empty() {
                lang.t(Msg::AdvEmptyDefault)
            } else {
                theme
            },
        ),
        (
            lang.t(Msg::AdvAi),
            if default_ai_tool.is_empty() {
                lang.t(Msg::AdvEmptyNone)
            } else {
                default_ai_tool
            },
        ),
        (
            lang.t(Msg::AdvImage),
            if default_image_app.is_empty() {
                lang.t(Msg::AdvEmptyNone)
            } else {
                default_image_app
            },
        ),
        (
            lang.t(Msg::AdvVideo),
            if default_video_app.is_empty() {
                lang.t(Msg::AdvEmptyNone)
            } else {
                default_video_app
            },
        ),
        (lang.t(Msg::AdvLanguage), lang_value.as_str()),
    ]
    .into_iter()
    .enumerate()
    {
        let active = index == focus;
        let marker = if active { "> " } else { "  " };
        rows.push_item(
            index,
            Line::from(vec![
                Span::styled(
                    format!("{marker}{label}: "),
                    if active {
                        Style::default()
                            .fg(modal_accent())
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::Gray)
                    },
                ),
                Span::styled(
                    truncate(value, inner_w.saturating_sub(label.chars().count() + 4)),
                    Style::default().fg(Color::White),
                ),
            ]),
        );
    }
    rows.push(Line::from(Span::styled(
        lang.t(Msg::AdvKonsoleHint),
        Style::default().fg(Color::DarkGray),
    )));
    rows.push(Line::from(vec![
        Span::styled(
            format!("{}: ", lang.t(Msg::AdvCatalog)),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled(
            truncate(
                &app.config_path_display,
                inner_w.saturating_sub(lang.t(Msg::AdvCatalog).chars().count() + 2),
            ),
            Style::default().fg(Color::Gray),
        ),
    ]));
    rows.push(Line::from(vec![
        Span::styled(
            format!("{}: ", lang.t(Msg::AdvUserSettings)),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled(
            truncate(
                &app.state_path_display,
                inner_w.saturating_sub(lang.t(Msg::AdvUserSettings).chars().count() + 2),
            ),
            Style::default().fg(Color::Gray),
        ),
    ]));
    if let Some(error) = error {
        rows.push(Line::from(Span::styled(
            format!(
                "{}: {}",
                lang.t(Msg::AdvErrorPrefix),
                truncate(error, inner_w.saturating_sub(7))
            ),
            Style::default().fg(Color::Red),
        )));
    }
    rows.push(Line::from(Span::styled(
        lang.t(Msg::AdvKeys),
        Style::default().fg(modal_accent()),
    )));
    let area = modal_area(screen, width, rows.height());
    rows.plan(area, Some(focus), true)
}

/// Modalların küçük terminallerde genişlik sınırına uyduğunu doğrular.
/// Etiketli tuş ipucu satırı: `Enter kabuk aç · c kontrol …`.
fn key_hints_line(pairs: &[(&str, &str)], width: usize) -> Vec<Line<'static>> {
    let accent = Style::default()
        .fg(modal_accent())
        .add_modifier(Modifier::BOLD);
    let muted = Style::default().fg(Color::Gray);
    let mut out = Vec::new();
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut used = 0usize;
    for (key, label) in pairs {
        let w = key.chars().count() + label.chars().count() + 3;
        if used > 0 && used + w > width {
            out.push(Line::from(std::mem::take(&mut spans)));
            used = 0;
        }
        spans.push(Span::styled(key.to_string(), accent));
        spans.push(Span::styled(format!(" {label}   "), muted));
        used += w;
    }
    if !spans.is_empty() {
        out.push(Line::from(spans));
    }
    out
}

/// Pratik modu: görev, deneme klasörü, ipucu/çözüm ve kontrol sonucu.
fn draw_practice(f: &mut Frame, screen: Rect, app: &App, session: &PracticeSession) {
    let lang = app.ui_lang().id().to_string();
    let en = lang.to_ascii_lowercase().starts_with("en");
    let width = 78
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(40);
    let inner_w = width.saturating_sub(4) as usize;
    let accent = modal_accent();
    let white = Style::default().fg(Color::White);
    let muted = Style::default().fg(Color::Gray);
    let dim = Style::default().fg(Color::DarkGray);
    let Some(cmd) = app.practice_command(session) else {
        return;
    };
    let count = cmd.practice.len();
    let Some(ex) = cmd.practice.get(session.index.min(count.saturating_sub(1))) else {
        return;
    };
    let label = |tr: &'static str, en_s: &'static str| if en { en_s } else { tr };
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(Span::styled(
        label("GÖREV", "TASK"),
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )));
    for part in super::wrap_text(ex.task.pick(&lang), inner_w) {
        lines.push(Line::from(Span::styled(
            part,
            white.add_modifier(Modifier::BOLD),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(label("Deneme klasörü: ", "Practice folder: "), dim),
        Span::styled(
            truncate(
                &session.sandbox.display().to_string(),
                inner_w.saturating_sub(17),
            ),
            muted,
        ),
    ]));
    let files = "notlar.txt  isimler.txt  app.log  veri.csv  a.txt  b.txt  eski.txt  script.sh  proje/  fotograflar/";
    for part in super::wrap_text(files, inner_w) {
        lines.push(Line::from(Span::styled(part, muted)));
    }
    if session.show_hint {
        let hint = ex.hint.pick(&lang);
        let hint = if hint.is_empty() {
            label(
                "Bu alıştırmanın ipucu yok; s ile çözüme bakabilirsin.",
                "No hint here; press s to see the solution.",
            )
        } else {
            hint
        };
        lines.push(Line::from(""));
        for (i, part) in super::wrap_text(hint, inner_w.saturating_sub(8))
            .into_iter()
            .enumerate()
        {
            let head = if i == 0 {
                label("İPUCU  ", "HINT   ")
            } else {
                "       "
            };
            lines.push(Line::from(vec![
                Span::styled(
                    head,
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(part, Style::default().fg(Color::Yellow)),
            ]));
        }
    }
    if session.show_solution {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled(
                label("ÇÖZÜM  ", "ANSWER "),
                Style::default()
                    .fg(Color::Magenta)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("$ ", dim),
            Span::styled(
                truncate(&ex.solution, inner_w.saturating_sub(9)),
                Style::default().fg(accent),
            ),
        ]));
    }
    lines.push(Line::from(""));
    match session.result {
        Some(true) => lines.push(Line::from(Span::styled(
            label("✓ Doğru! Kontrol geçti.", "✓ Correct! The check passed."),
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
        ))),
        Some(false) => lines.push(Line::from(Span::styled(
            truncate(
                &if en {
                    format!("✗ Not yet — {} doesn't look right. Try again (Enter) or press h.", ex.check.path)
                } else {
                    format!("✗ Henüz değil — {} beklendiği gibi değil. Yeniden dene (Enter) ya da h.", ex.check.path)
                },
                inner_w,
            ),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ))),
        None => {
            for part in super::wrap_text(
                label(
                    "Enter ile bu klasörde bir kabuk açılır. Komutunu yaz, exit ile dön; Nova sonucu kontrol eder.",
                    "Enter opens a shell in this folder. Type your command, exit to come back; Nova checks the result.",
                ),
                inner_w,
            ) {
                lines.push(Line::from(Span::styled(part, muted)));
            }
        }
    }
    lines.push(Line::from(""));
    let mut keys: Vec<(&str, &str)> = vec![
        ("Enter", label("kabuk aç", "open shell")),
        ("c", label("kontrol", "check")),
        ("h", label("ipucu", "hint")),
        ("s", label("çözüm", "answer")),
        ("r", label("sıfırla", "reset")),
    ];
    if count > 1 {
        keys.push(("n", label("sonraki", "next")));
    }
    keys.push(("Esc", label("kapat", "close")));
    lines.extend(key_hints_line(&keys, inner_w));

    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let height = (lines.len() as u16).min(max_h.max(8));
    let area = modal_area(screen, width, height);
    f.render_widget(Clear, area);
    let progress = if session.passed.is_empty() {
        String::new()
    } else {
        format!(" · ✓{}", session.passed.len())
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title(format!(
            " ◆ {} · {}  ({}/{}){progress} ",
            label("Pratik", "Practice"),
            cmd.name,
            session.index + 1,
            count
        ));
    let inner = block.inner(area);
    f.render_widget(block, area);
    f.render_widget(Paragraph::new(lines), inner);
}

/// Kopya kâğıdı: seçilen komutlar ve dışa aktarma.
fn draw_cheat_sheet(f: &mut Frame, screen: Rect, app: &App, message: Option<&str>) {
    let lang = app.ui_lang().id().to_string();
    let en = lang.to_ascii_lowercase().starts_with("en");
    let label = |tr: &'static str, en_s: &'static str| if en { en_s } else { tr };
    let width = 72
        .min(screen.width.saturating_sub(MODAL_MARGIN * 2))
        .max(40);
    let inner_w = width.saturating_sub(4) as usize;
    let accent = modal_accent();
    let muted = Style::default().fg(Color::Gray);
    let cmds = app.cheat_sheet_commands();
    let mut lines: Vec<Line> = Vec::new();
    if cmds.is_empty() {
        for part in super::wrap_text(
            label(
                "Henüz komut yok. Komut listesinde Space'e bas; seçtiklerin burada toplanır.",
                "No commands yet. Press Space on a command; your picks gather here.",
            ),
            inner_w,
        ) {
            lines.push(Line::from(Span::styled(part, muted)));
        }
    } else {
        let max_rows = screen.height.saturating_sub(16).max(4) as usize;
        for (i, c) in cmds.iter().enumerate().take(max_rows) {
            let summary = c.summary.pick(&lang);
            let head = format!("{:>2}. ", i + 1);
            let name_w = head.chars().count() + c.name.chars().count();
            lines.push(Line::from(vec![
                Span::styled(head, Style::default().fg(Color::DarkGray)),
                Span::styled(
                    c.name.clone(),
                    Style::default().fg(accent).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(
                        "  {}",
                        truncate(summary, inner_w.saturating_sub(name_w + 2))
                    ),
                    muted,
                ),
            ]));
        }
        if cmds.len() > max_rows {
            lines.push(Line::from(Span::styled(
                format!("   … +{}", cmds.len() - max_rows),
                muted,
            )));
        }
    }
    lines.push(Line::from(""));
    let dir = app.cheat_sheet_dir();
    let home = app.home_dir.display().to_string();
    let shown = dir.display().to_string().replacen(&home, "~", 1);
    lines.push(Line::from(vec![
        Span::styled(
            label("Kaydedilecek yer: ", "Saves to: "),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled(truncate(&shown, inner_w.saturating_sub(18)), muted),
    ]));
    if let Some(msg) = message {
        lines.push(Line::from(""));
        let ok = msg.starts_with('✓');
        for part in super::wrap_text(msg, inner_w) {
            lines.push(Line::from(Span::styled(
                part,
                Style::default()
                    .fg(if ok { Color::Green } else { Color::Yellow })
                    .add_modifier(Modifier::BOLD),
            )));
        }
    }
    lines.push(Line::from(""));
    lines.extend(key_hints_line(
        &[
            ("m", label("Markdown kaydet", "save Markdown")),
            ("p", label("PDF kaydet", "save PDF")),
            ("x", label("listeyi temizle", "clear list")),
            ("Esc", label("kapat", "close")),
        ],
        inner_w,
    ));
    let max_h = screen
        .height
        .saturating_sub(MODAL_MARGIN * 2)
        .saturating_sub(2);
    let height = (lines.len() as u16).min(max_h.max(8));
    let area = modal_area(screen, width, height);
    f.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title(format!(
            " ◆ {} ({}) ",
            label("Kopya kâğıdı", "Cheat sheet"),
            cmds.len()
        ));
    let inner = block.inner(area);
    f.render_widget(block, area);
    f.render_widget(Paragraph::new(lines), inner);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_area_never_exceeds_screen() {
        for w in 1..=120u16 {
            for h in 1..=40u16 {
                let screen = Rect::new(0, 0, w, h);
                let area = modal_area(screen, 76, 30);
                assert!(area.width <= w, "genişlik taştı: {w}x{h}");
                assert!(area.height <= h, "yükseklik taştı: {w}x{h}");
                assert!(area.right() <= w && area.bottom() <= h);
            }
        }
    }

    #[test]
    fn wrapped_lines_counts_long_text() {
        assert_eq!(wrapped_lines("abc", 10), 1);
        assert_eq!(wrapped_lines("a\nb", 10), 2);
        assert_eq!(wrapped_lines(&"x".repeat(25), 10), 3);
    }

    #[test]
    fn dialogs_use_the_accent_of_the_chosen_theme() {
        for theme in crate::ui::UiTheme::all() {
            let mut app = App::new(crate::catalog::Catalog::default());
            app.state.file.prefs.theme = Some(theme.id().into());
            app.modal = Modal::ToolForm(Box::default());
            let backend = ratatui::backend::TestBackend::new(100, 30);
            let mut terminal = ratatui::Terminal::new(backend).unwrap();
            // Yalnızca pencere çizilir; ana ekranın vurgusu karışmaz.
            terminal.draw(|f| draw(f, &app)).unwrap();
            let buf = terminal.backend().buffer();
            let corner = buf.content().iter().find(|c| c.symbol() == "┌").unwrap();
            assert_eq!(corner.fg, theme.palette().accent, "{theme:?}");
        }
    }

    /// Ana ekranın üstüne açılmış dosya seçicinin ekran satırları.
    fn file_picker_screen(dir: &std::path::Path) -> Vec<String> {
        let catalog = crate::catalog::loader::builtin_catalog().expect("gömülü katalog");
        let catalog = crate::catalog::Catalog::from_entries(catalog).expect("katalog");
        let mut app = App::new(catalog);
        app.modal = Modal::FilePicker {
            state: FilePickerState::new(dir),
        };
        let (w, h) = (100u16, 30u16);
        let backend = ratatui::backend::TestBackend::new(w, h);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal.draw(|f| crate::ui::draw(f, &app)).unwrap();
        let buf = terminal.backend().buffer();
        (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect())
            .collect()
    }

    #[test]
    fn file_picker_covers_the_screen_and_shows_its_folder() {
        let dir = std::env::temp_dir().join(format!(
            "nova-dosya-secici-cizim-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        for sub in ["alfa", "beta"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        std::fs::write(dir.join("gama.txt"), "x").unwrap();
        let rows = file_picker_screen(&dir);
        let screen = rows.join("\n");
        let _ = std::fs::remove_dir_all(&dir);

        // Tam ekran pencere: ana ekranın yazıları satır aralarından görünmez.
        for text in ["Araçlarım", "Kategoriler", "Yardımcılar"] {
            assert!(!screen.contains(text), "'{text}' sızıyor:\n{screen}");
        }
        // Başlık hangi klasörde olunduğunu ve kaç öğe olduğunu gösterir.
        // Uzun yol sondan kısalır; nerede kısaldığı geçici klasöre bağlıdır.
        let folder: String = dir.display().to_string().chars().take(40).collect();
        assert!(
            rows[0].contains(&folder) && rows[0].contains("(3)"),
            "başlık görünmüyor:\n{screen}"
        );
        // Tuş ipucu hâlâ ekranda.
        assert!(screen.contains("Esc: kapat"), "ipucu yok:\n{screen}");
        // Seçili satırda tek işaret.
        let selected = rows.iter().find(|r| r.contains("alfa")).unwrap();
        assert_eq!(selected.matches('▶').count(), 1, "{selected}");
    }

    #[test]
    fn file_picker_error_keeps_the_title_and_the_hint_visible() {
        let missing =
            std::env::temp_dir().join(format!("nova-dosya-secici-yok-{}", std::process::id()));
        let rows = file_picker_screen(&missing);
        let screen = rows.join("\n");
        assert!(screen.contains("Hata: Dizin okunamadı"), "{screen}");
        assert!(rows[0].contains("(0)"), "başlık örtüldü:\n{screen}");
        assert!(screen.contains("Esc: kapat"), "ipucu örtüldü:\n{screen}");
    }
}
