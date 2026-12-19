//! Açılır pencerelerde fare: tekerlek ↑/↓ tuşu gibidir, sol tık satırı seçer,
//! seçili satıra tık Enter'dır; formlarda tık yalnızca alana odaklanır.
//!
//! Tıklama noktaları ekrandan okunur: pencere test arka ucunda çizilir ve
//! etiketin çizildiği hücreye tıklanır. Çizim ile fare eşlemesi ayrışırsa
//! (ör. sarılan uzun başlık seçenekleri aşağı kaydırırsa) testler kırmızı olur.

use super::*;
use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};

const W: u16 = 100;
const H: u16 = 30;

/// Terminal boyutu bilinen örnek uygulama.
fn modal_app() -> App {
    let mut app = sample_app();
    app.terminal_size = Some((W, H));
    app
}

/// Yalnızca açık pencereyi boş ekrana çizer; satırları hücre hücre verir.
///
/// Ana ekran çizilmez: aranan metin başka bir panelde de geçse bile
/// bulunan yer pencerenin içidir.
fn modal_cells(app: &App) -> Vec<Vec<String>> {
    let (w, h) = app.terminal_size.expect("terminal boyutu");
    let backend = ratatui::backend::TestBackend::new(w, h);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal.draw(|f| crate::ui::modal::draw(f, app)).unwrap();
    let buf = terminal.backend().buffer();
    (0..h)
        .map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect())
        .collect()
}

/// `text`in pencerede çizildiği ilk hücre (sütun, satır).
fn spot(app: &App, text: &str) -> (u16, u16) {
    let rows = modal_cells(app);
    for (y, cells) in rows.iter().enumerate() {
        let line = cells.concat();
        let Some(byte) = line.find(text) else {
            continue;
        };
        // Bayt konumunu hücreye çevir (Türkçe harfler çok baytlı).
        let mut at = 0;
        for (x, cell) in cells.iter().enumerate() {
            if at == byte {
                return (x as u16, y as u16);
            }
            at += cell.len();
        }
    }
    let screen: Vec<String> = rows.iter().map(|cells| cells.concat()).collect();
    panic!("'{text}' pencerede yok:\n{}", screen.join("\n"));
}

fn click(app: &mut App, (x, y): (u16, u16)) {
    app.handle_mouse(mouse_down(x, y)).unwrap();
}

/// `text`in çizildiği hücreye tıklar.
fn click_on(app: &mut App, text: &str) {
    let at = spot(app, text);
    click(app, at);
}

fn wheel(app: &mut App, kind: MouseEventKind) {
    app.handle_mouse(MouseEvent {
        kind,
        column: W / 2,
        row: H / 2,
        modifiers: KeyModifiers::empty(),
    })
    .unwrap();
}

fn installed_menu(name: &str, index: usize) -> modal::Modal {
    modal::Modal::StoreInstalledMenu {
        // Mağazada olmayan kimlik: kaldırma sorusu ana makineye bakmaz.
        id: "fare-deneme".into(),
        name: name.into(),
        index,
    }
}

#[test]
fn wheel_moves_list_selection_like_arrow_keys() {
    let mut app = modal_app();
    app.modal = modal::Modal::Onboarding { index: 0 };
    wheel(&mut app, MouseEventKind::ScrollDown);
    assert_eq!(app.modal, modal::Modal::Onboarding { index: 1 });
    // Son seçenekte durur (↓ gibi).
    wheel(&mut app, MouseEventKind::ScrollDown);
    wheel(&mut app, MouseEventKind::ScrollDown);
    assert_eq!(app.modal, modal::Modal::Onboarding { index: 2 });
    wheel(&mut app, MouseEventKind::ScrollUp);
    assert_eq!(app.modal, modal::Modal::Onboarding { index: 1 });
}

#[test]
fn wheel_scrolls_the_job_log() {
    let mut app = modal_app();
    app.modal = modal::Modal::JobProgress {
        kind: crate::progress::JobKind::StoreInstall,
        title: "Deneme".into(),
        command: "true".into(),
        phase: "Kuruluyor".into(),
        status_line: String::new(),
        log: (0..20).map(|i| format!("satır {i}")).collect(),
        log_scroll: 0,
        spinner: 0,
        done: None,
    };
    // Yukarı: eski satırlara (↑ gibi).
    wheel(&mut app, MouseEventKind::ScrollUp);
    wheel(&mut app, MouseEventKind::ScrollUp);
    assert!(
        matches!(app.modal, modal::Modal::JobProgress { log_scroll: 2, .. }),
        "{:?}",
        app.modal
    );
    wheel(&mut app, MouseEventKind::ScrollDown);
    assert!(
        matches!(app.modal, modal::Modal::JobProgress { log_scroll: 1, .. }),
        "{:?}",
        app.modal
    );
}

#[test]
fn wheel_leaves_form_focus_alone() {
    // Formda ↑↓ alan değiştirir; tekerlek odağı kaydırmamalı.
    let mut app = modal_app();
    app.modal = modal::Modal::ToolForm(Box::default());
    wheel(&mut app, MouseEventKind::ScrollDown);
    let modal::Modal::ToolForm(form) = &app.modal else {
        panic!("form açık kalmalı: {:?}", app.modal);
    };
    assert_eq!(form.focus, 0);
}

#[test]
fn click_selects_a_row_and_a_click_on_the_selected_row_activates_it() {
    let mut app = modal_app();
    app.modal = installed_menu("Deneme", 1);
    let uninstall = spot(&app, "Kaldır / uninstall");

    click(&mut app, uninstall);
    assert_eq!(
        app.modal,
        installed_menu("Deneme", 0),
        "ilk tık yalnızca seçer"
    );

    click(&mut app, uninstall);
    assert!(
        matches!(
            app.modal,
            modal::Modal::Confirm {
                action: modal::ConfirmAction::UninstallStoreApp { .. },
                ..
            }
        ),
        "seçili satıra tık Enter gibidir (kaldırma onayı sorulur): {:?}",
        app.modal
    );
}

#[test]
fn click_on_title_hint_or_outside_the_box_changes_nothing() {
    let mut app = modal_app();
    app.modal = installed_menu("Deneme", 1);
    for text in ["kurulu — ne yapılsın?", "Esc vazgeç"] {
        click_on(&mut app, text);
        assert_eq!(
            app.modal,
            installed_menu("Deneme", 1),
            "'{text}' satırı seçilmez"
        );
    }
    // Kutunun dışı pencereyi kapatmaz (formlarda yazı kaybolmasın).
    click(&mut app, (0, 0));
    assert_eq!(app.modal, installed_menu("Deneme", 1));
}

#[test]
fn wrapped_title_does_not_shift_row_clicks() {
    // Uzun ad başlığı birkaç satıra sarar; seçenekler aşağı kayar.
    let name = "çok-uzun-bir-uygulama-adı-".repeat(3);
    let mut app = modal_app();
    app.modal = installed_menu(&name, 0);
    click_on(&mut app, "Güncelleme denetle");
    assert_eq!(app.modal, installed_menu(&name, 1));
    click_on(&mut app, "Kaldır / uninstall");
    assert_eq!(app.modal, installed_menu(&name, 0));
}

#[test]
fn onboarding_hint_line_belongs_to_its_option() {
    let mut app = modal_app();
    app.modal = modal::Modal::Onboarding { index: 0 };
    let lang = app.ui_lang();
    // Seçeneğin altındaki açıklama satırı da o seçeneği seçer.
    click_on(&mut app, lang.t(crate::i18n::Msg::OnboardingSomeHint));
    assert_eq!(app.modal, modal::Modal::Onboarding { index: 1 });
    // Seçili seçeneğe tık: seviye kaydedilir, pencere kapanır.
    click_on(&mut app, lang.t(crate::i18n::Msg::OnboardingSome));
    assert_eq!(app.modal, modal::Modal::None);
    assert_eq!(app.state.file.commands_level, Some(1));
}

#[test]
fn history_rows_skip_section_headings() {
    let mut app = modal_app();
    mark_all_installed(&mut app);
    for entry in app.catalog.entries_mut().iter_mut().take(2) {
        entry.favorite = true;
    }
    let items = app.quick_access_items();
    assert!(
        matches!(
            items.get(1),
            Some(crate::app::hub::QuickItem::FavoriteTool { .. })
        ),
        "en az iki favori araç gerekli: {items:?}"
    );
    app.quick_access_index = 0;
    app.modal = modal::Modal::History;

    // Bölüm başlığı satırı seçilebilir değil.
    click_on(&mut app, "FAVORİ ARAÇLAR");
    assert_eq!(app.quick_access_index, 0);
    assert_eq!(app.modal, modal::Modal::History);

    click_on(&mut app, &format!("★ {}", items[1].name()));
    assert_eq!(app.quick_access_index, 1);
    assert_eq!(app.modal, modal::Modal::History, "ilk tık yalnızca seçer");
}

#[test]
fn form_click_focuses_the_field_without_submitting() {
    let mut app = modal_app();
    app.modal = modal::Modal::ToolForm(Box::default());
    let lang = app.ui_lang();
    let label = form::FIELD_ORDER[3].label_for(lang);
    let spot_label = spot(&app, &format!("{label}:"));
    click(&mut app, spot_label);
    let modal::Modal::ToolForm(form) = &app.modal else {
        panic!("form açık kalmalı: {:?}", app.modal);
    };
    assert_eq!(form.focus, 3);
    // Odaklı alana yeniden tık formu göndermez (Enter gibi davranmaz).
    click(&mut app, spot_label);
    let modal::Modal::ToolForm(form) = &app.modal else {
        panic!("form açık kalmalı: {:?}", app.modal);
    };
    assert_eq!(form.focus, 3);
}

#[test]
fn advanced_settings_click_focuses_the_field_without_saving() {
    let mut app = modal_app();
    app.open_advanced_settings_modal();
    let lang = app.ui_lang();
    let label = lang.t(crate::i18n::Msg::AdvWorkdir);
    let spot_label = spot(&app, &format!("{label}:"));
    for _ in 0..2 {
        click(&mut app, spot_label);
        assert!(
            matches!(app.modal, modal::Modal::Settings { focus: 1, .. }),
            "{:?}",
            app.modal
        );
    }
}

#[test]
fn confirm_dialog_ignores_clicks_and_wheel() {
    // Onay yalnızca klavyeyle: önceki penceredeki çift tık yanlışlıkla
    // kaldırmayı onaylamasın.
    let mut app = modal_app();
    app.modal = installed_menu("Deneme", 0);
    let uninstall = spot(&app, "Kaldır / uninstall");
    click(&mut app, uninstall);
    let confirm = app.modal.clone();
    assert!(
        matches!(confirm, modal::Modal::Confirm { .. }),
        "{confirm:?}"
    );
    click(&mut app, uninstall);
    click_on(&mut app, "onayla");
    wheel(&mut app, MouseEventKind::ScrollDown);
    assert_eq!(app.modal, confirm);
}

#[test]
fn file_picker_click_selects_and_a_second_click_enters_the_folder() {
    let root = std::env::temp_dir().join(format!(
        "nova-modal-mouse-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    for dir in ["alfa", "beta"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("gama.txt"), "x").unwrap();
    let mut app = modal_app();
    app.modal = modal::Modal::FilePicker {
        state: crate::file_picker::FilePickerState::new(&root),
    };
    let beta = spot(&app, "beta");
    click(&mut app, beta);
    let modal::Modal::FilePicker { state } = &app.modal else {
        panic!("dosya seçici açık kalmalı: {:?}", app.modal);
    };
    assert_eq!(state.selected_name(), Some("beta"));
    assert_eq!(state.current_dir, root);

    click(&mut app, beta);
    let modal::Modal::FilePicker { state } = &app.modal else {
        panic!("dosya seçici açık kalmalı: {:?}", app.modal);
    };
    assert_eq!(state.current_dir, root.join("beta"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn clicks_before_the_terminal_size_is_known_are_ignored() {
    let mut app = sample_app();
    app.terminal_size = None;
    app.modal = installed_menu("Deneme", 1);
    click(&mut app, (40, 14));
    assert_eq!(app.modal, installed_menu("Deneme", 1));
}

#[test]
fn palette_click_selects_result_then_second_click_activates_it() {
    let mut app = modal_app();
    app.open_palette();
    let items = app.palette_items("");
    let second = items[1].name.clone();
    click_on(&mut app, &second);
    assert!(
        matches!(app.modal, modal::Modal::Palette { index: 1, .. }),
        "{:?}",
        app.modal
    );
    let target = items[1].target.clone();
    click_on(&mut app, &second);
    assert!(
        !matches!(app.modal, modal::Modal::Palette { .. }),
        "ikinci tık {target:?} hedefine gitmeliydi"
    );
}

#[test]
fn palette_scrolls_with_selection_and_clicks_map_to_scrolled_rows() {
    let mut app = sample_app();
    app.terminal_size = Some((W, 12));
    mark_all_installed(&mut app);
    app.modal = modal::Modal::Palette {
        query: "e".into(),
        index: 0,
    };
    let items = app.palette_items("e");
    assert!(items.len() > 10, "kaydırma için yeterli sonuç olmalı");
    for _ in 0..9 {
        app.handle_key(key(crossterm::event::KeyCode::Down))
            .unwrap();
    }
    // Seçili satır görünür olmalı (pencere seçime göre kaydı).
    let selected = items[9].name.clone();
    let (x, y) = spot(&app, &selected);
    click(&mut app, (x, y));
    // Seçili satıra tık Enter'dır: palet kapanır.
    assert!(!matches!(app.modal, modal::Modal::Palette { .. }));
}
