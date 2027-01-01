//! `app` birim testleri.

use super::*;
use crate::detection::InstalledStatus;

mod modal_mouse;
mod page_answer;
mod page_apps;
mod page_changes;
mod page_columns;
mod page_commands;
mod page_desktop;
mod page_drill;
mod page_explain;
mod page_forms;
mod page_languages;
mod page_move;
mod page_nova;
mod page_random;
mod page_repair;
mod page_script;
mod page_search;
mod page_setting;
mod page_setup;
mod page_setup_list;
mod page_setup_root;
mod page_space;
mod page_startup;
mod page_store;
mod page_work;
mod pages;
mod palette;
mod search_ranking;
mod update_all;

/// Test için kategori adını `CATEGORIES` indeksine çevirir.
fn category_index(name: &str) -> usize {
    CATEGORIES
        .iter()
        .position(|c| *c == name)
        .unwrap_or_else(|| panic!("bilinmeyen kategori: {name}"))
}

/// Ana listede tüm araçları "kurulu" gösterir (filtre testleri için).
fn mark_all_installed(app: &mut App) {
    for entry in app.catalog.entries_mut() {
        entry.status = InstalledStatus::Installed;
    }
}

/// Test Nova self-update sağlayıcısı (ağ yok).
struct FakeNovaUpdateProvider {
    current: crate::update::Version,
    latest: Result<Option<crate::update::GitHubRelease>, String>,
}

impl crate::update::UpdateProvider for FakeNovaUpdateProvider {
    fn current_version(&self) -> crate::update::Version {
        self.current.clone()
    }
    fn fetch_latest_release(&self) -> Result<Option<crate::update::GitHubRelease>, String> {
        self.latest.clone()
    }
}

fn fake_nova_provider_no_release() -> Arc<dyn crate::update::UpdateProvider + Send + Sync> {
    Arc::new(FakeNovaUpdateProvider {
        current: crate::update::Version::parse("0.1.0").unwrap(),
        latest: Ok(None),
    })
}

/// Gerçek gömülü katalogla oluşturulmuş uygulama.
///
/// Kullanıcının kendi `config.toml` dosyası okunmaz; testler makineye
/// göre değişmemeli. Nova self-update ağına çıkmaz (sahte sağlayıcı).
#[test]
fn commands_detail_scroll_stops_at_content_end() {
    let mut app = sample_app();
    app.select_commands_tab();
    app.commands_detail_scroll_max.set(5);
    app.focus = PanelFocus::CommandsDetail;
    for _ in 0..20 {
        app.scroll_commands_detail_down(3);
    }
    assert_eq!(app.commands_detail_scroll, 5);
    // Yukarı ilk basışta hemen içerik görünür (boş ofset birikmez).
    app.commands_detail_scroll = 40;
    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::PageUp,
        crossterm::event::KeyModifiers::NONE,
    ))
    .ok();
    assert_eq!(app.commands_detail_scroll, 2);
}

#[test]
fn update_summary_names_apps_and_points_to_update_center() {
    let app = sample_app();
    let msg = app.update_check_summary();
    assert!(msg.contains("güncel"), "{msg}");
}

/// Testin kendi koyduğu dosyalardan başka program bulunmayan makine.
fn nothing_installed(program: &str) -> (InstalledStatus, Option<PathBuf>) {
    match program.contains('/') {
        true => crate::detection::resolve(program),
        false => (InstalledStatus::Missing, None),
    }
}

fn sample_app() -> App {
    sample_app_with_category("Sistem ve Kaynak Kullanımı")
}

fn sample_app_with_category(category: &str) -> App {
    let catalog = crate::catalog::loader::builtin_catalog().expect("gömülü katalog okunmalı");
    let catalog = Catalog::from_entries(catalog).expect("katalog oluşturulamadı");
    let mut app = App::new(catalog.clone());
    // Testin koştuğu makinede kurulu olanlar sonucu değiştirmesin.
    app.catalog = catalog;
    app.world.detect = nothing_installed;
    app.refresh_detection();
    app.category_index = category_index(category);
    app.update_provider = fake_nova_provider_no_release();
    app
}

#[test]
fn new_app_is_running_with_category_focus() {
    let app = sample_app();
    assert!(app.running);
    assert_eq!(app.focus, PanelFocus::Category);
    assert!(!app.search_active);
    assert!(!app.favorite_only);
    assert!(!app.show_help);
}

#[test]
fn esc_twice_quits_app() {
    let mut app = sample_app();
    let esc = crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::empty(),
    );
    app.handle_key(esc).unwrap();
    assert!(app.running, "ilk Esc uygulamayı kapatmamalı");
    app.handle_key(esc).unwrap();
    assert!(!app.running);
}

#[test]
fn esc_arm_resets_after_other_key() {
    let mut app = sample_app();
    let esc = crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::empty(),
    );
    app.handle_key(esc).unwrap();
    app.handle_key(key(crossterm::event::KeyCode::Down))
        .unwrap();
    app.handle_key(esc).unwrap();
    assert!(app.running);
}

#[test]
fn esc_steps_focus_back_instead_of_quitting() {
    let mut app = sample_app();
    app.focus = PanelFocus::Tool;
    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert!(app.running);
    assert_eq!(app.focus, PanelFocus::Category);
}

#[test]
fn q_quits_app() {
    let mut app = sample_app();
    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('q'),
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert!(!app.running);
}

#[test]
fn toggle_search_mode() {
    let mut app = sample_app();
    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('/'),
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert!(app.search_active);
}

#[test]
fn esc_cancels_search() {
    let mut app = sample_app();
    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('/'),
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert!(app.search_active);

    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert!(!app.search_active);
    assert!(app.search_query.is_empty());
}

#[test]
fn toggle_favorite_updates_status() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.focus = PanelFocus::Tool;
    app.category_index = category_index("Sistem ve Kaynak Kullanımı");
    app.tool_index = 0;

    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('f'),
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert!(
        app.status_message.contains("favorilere eklendi")
            || app.status_message.contains("favorilerden çıkarıldı")
    );
}

#[test]
fn toggle_favorite_filter() {
    let mut app = sample_app();
    assert!(!app.favorite_only);

    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('c'),
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert!(app.favorite_only);

    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('c'),
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert!(!app.favorite_only);
}

#[test]
fn panel_switching() {
    let mut app = sample_app();
    assert_eq!(app.focus, PanelFocus::Category);

    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('l'),
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert_eq!(app.focus, PanelFocus::Tool);

    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('h'),
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert_eq!(app.focus, PanelFocus::Category);
}

#[test]
fn category_navigation_is_bounded() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    let visible = app.visible_category_indices();
    assert!(visible.len() >= 2, "en az iki görünür kategori");
    app.category_index = visible[0];
    app.move_down();
    assert_eq!(app.category_index, visible[1]);
    for _ in 0..CATEGORIES.len() + 5 {
        app.move_down();
    }
    assert_eq!(app.tab, Tab::Settings, "son satır Ayarlar olmalı");
    for _ in 0..CATEGORIES.len() + 5 {
        app.move_up();
    }
    assert!(!matches!(app.tab, Tab::Store | Tab::Settings));
    assert_eq!(app.category_index, visible[0]);
}

#[test]
fn filtered_tools_empty_when_no_match() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    // Seçili kategori "Sistem ve Kaynak Kullanımı", içinde araçlar var.
    assert!(!app.filtered_tools().is_empty());
}

#[test]
fn filtered_tools_hides_uninstalled() {
    let mut app = sample_app();
    for entry in app.catalog.entries_mut() {
        entry.status = InstalledStatus::Missing;
    }
    assert!(
        app.filtered_tools().is_empty(),
        "kurulu olmayan araçlar ana listede görünmemeli"
    );
    // Mağaza hâlâ tüm kayıtları gösterir.
    assert!(!app.filtered_store_apps().is_empty());
}

#[test]
fn toggle_help() {
    let mut app = sample_app();
    assert!(!app.show_help);
    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('?'),
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert!(app.show_help);
}
fn key(code: crossterm::event::KeyCode) -> crossterm::event::KeyEvent {
    crossterm::event::KeyEvent::new(code, crossterm::event::KeyModifiers::empty())
}

fn typed(c: char) -> crossterm::event::KeyEvent {
    key(crossterm::event::KeyCode::Char(c))
}

/// Her modalı açar ve verilen tuşlarla yazı yazılınca modalın
/// kapanmadığını doğrular.
///
/// Regresyon: modal düğümü `self.modal`den dışarı alınırken modalın
/// `None` varken gözlenmesi, yazılan karakterde modalı kapatıyordu.
#[test]
fn typing_inside_modal_never_closes_it() {
    type IsOpen = fn(&modal::Modal) -> bool;
    let openers: Vec<(char, IsOpen)> = vec![
        ('P', |m| matches!(m, modal::Modal::ProjectPicker { .. })),
        ('R', |m| matches!(m, modal::Modal::History)),
        ('N', |m| matches!(m, modal::Modal::ToolForm(_))),
    ];
    for (opener, is_open) in openers {
        let mut app = sample_app();
        app.handle_key(typed(opener)).unwrap();
        assert!(is_open(&app.modal), "'{opener}' modalı açmadı");
        for c in ['/', 't', 'm', 'p', 'Z'] {
            app.handle_key(typed(c)).unwrap();
            assert!(
                is_open(&app.modal),
                "'{opener}' modalı '{c}' yazılınca kapandı: {:?}",
                app.modal
            );
        }
    }
    // S artık Ayarlar sekmesine gider; gelişmiş modal ayrı açılır.
    let mut app = sample_app();
    app.handle_key(typed('S')).unwrap();
    assert_eq!(app.tab, Tab::Settings);
    assert!(!app.modal.is_open());
    app.open_advanced_settings_modal();
    assert!(matches!(app.modal, modal::Modal::Settings { .. }));
    for c in ['/', 't', 'm', 'p', 'Z'] {
        app.handle_key(typed(c)).unwrap();
        assert!(
            matches!(app.modal, modal::Modal::Settings { .. }),
            "gelişmiş ayarlar '{c}' ile kapandı"
        );
    }
}

#[test]
fn project_add_typing_accumulates_and_backspace_pops() {
    let mut app = sample_app();
    app.handle_key(typed('P')).unwrap();
    app.handle_key(typed('A')).unwrap();
    for c in ['/', 't', 'm', 'p'] {
        app.handle_key(typed(c)).unwrap();
    }
    assert_eq!(
        app.modal,
        modal::Modal::ProjectAdd {
            input: "/tmp".into(),
            error: None,
        }
    );
    app.handle_key(key(crossterm::event::KeyCode::Backspace))
        .unwrap();
    app.handle_key(key(crossterm::event::KeyCode::Left))
        .unwrap();
    assert_eq!(
        app.modal,
        modal::Modal::ProjectAdd {
            input: "/tm".into(),
            error: None,
        }
    );
    app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
    assert_eq!(app.modal, modal::Modal::ProjectPicker { index: 0 });
}

#[test]
fn picker_shortcuts_do_not_reach_main_screen() {
    let mut app = sample_app();
    app.handle_key(typed('P')).unwrap();
    // 'q' ana ekranda çıkıştır; modal açıkken etkisiz kalmalı.
    app.handle_key(typed('q')).unwrap();
    assert!(app.running);
    app.handle_key(typed('j')).unwrap();
    app.handle_key(typed('k')).unwrap();
    assert!(matches!(app.modal, modal::Modal::ProjectPicker { .. }));
}

#[test]
fn esc_closes_project_picker() {
    let mut app = sample_app();
    app.handle_key(typed('P')).unwrap();
    assert_eq!(app.modal, modal::Modal::ProjectPicker { index: 0 });
    app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
    assert_eq!(app.modal, modal::Modal::None);
    // Picker kapandıktan sonra ana ekran tuşları yeniden çalışır.
    app.handle_key(typed('j')).unwrap();
    assert_eq!(app.modal, modal::Modal::None);
}

#[test]
fn esc_closes_history() {
    let mut app = sample_app();
    app.handle_key(typed('R')).unwrap();
    assert_eq!(app.modal, modal::Modal::History);
    app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
    assert_eq!(app.modal, modal::Modal::None);
}

#[test]
fn history_x_asks_for_confirmation_and_n_cancels() {
    let mut app = sample_app();
    app.handle_key(typed('R')).unwrap();
    assert_eq!(app.modal, modal::Modal::History);
    app.handle_key(typed('z')).unwrap();
    assert_eq!(app.modal, modal::Modal::History);
    app.handle_key(typed('X')).unwrap();
    assert!(matches!(app.modal, modal::Modal::Confirm { .. }));
    app.handle_key(typed('n')).unwrap();
    assert_eq!(app.modal, modal::Modal::None);
}

#[test]
fn tool_form_keeps_typed_values() {
    let mut app = sample_app();
    app.handle_key(typed('N')).unwrap();
    for c in ['x', 'y'] {
        app.handle_key(typed(c)).unwrap();
    }
    app.handle_key(key(crossterm::event::KeyCode::Tab)).unwrap();
    app.handle_key(typed('Z')).unwrap();
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    let modal::Modal::ToolForm(form) = &app.modal else {
        panic!("form modaldan çıktı: {:?}", app.modal);
    };
    assert_eq!(form.name, "xy");
    assert_eq!(form.description, "Z");
    // Zorunlu alanlar boş: Enter ilk hatalı alana (çalıştırılabilir) odaklar.
    assert_eq!(form.focus, 3);
}

#[test]
fn tool_form_esc_closes_it() {
    let mut app = sample_app();
    app.handle_key(typed('N')).unwrap();
    app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
    assert_eq!(app.modal, modal::Modal::None);
}

/// Fare sol-tuş tıklaması üretir.
fn mouse_down(x: u16, y: u16) -> crossterm::event::MouseEvent {
    crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: x,
        row: y,
        modifiers: crossterm::event::KeyModifiers::empty(),
    }
}

/// Fare tekerleği aşağı.
fn mouse_scroll_down() -> crossterm::event::MouseEvent {
    crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::ScrollDown,
        column: 0,
        row: 0,
        modifiers: crossterm::event::KeyModifiers::empty(),
    }
}

#[test]
fn mouse_click_selects_category() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.terminal_size = Some((100, 30));
    app.focus = PanelFocus::Tool;
    // Borders::ALL: içerik_top=2 üst kenarlık; ilk öğe y=3 → index 0.
    // İkinci kategori: y = 4.
    app.handle_mouse(mouse_down(5, 4)).unwrap();
    assert_eq!(app.focus, PanelFocus::Category);
    let visible = app.visible_category_indices();
    assert_eq!(app.category_index, visible[1]);
    assert_eq!(app.tool_index, 0);
}

#[test]
fn mouse_click_selects_tool() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.terminal_size = Some((100, 30));
    app.focus = PanelFocus::Category;
    app.category_index = category_index("Sistem ve Kaynak Kullanımı");
    // Araç paneli: x >= pane_secondary (varsayılan 28); Borders::ALL sonrası ilk araç y = 3.
    app.handle_mouse(mouse_down(40, 3)).unwrap();
    assert_eq!(app.focus, PanelFocus::Tool);
    assert!(!app.filtered_tools().is_empty());
    assert_eq!(app.tool_index, 0);
}

#[test]
fn mouse_click_on_list_border_is_ignored() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.terminal_size = Some((100, 30));
    app.focus = PanelFocus::Tool;
    let before = app.category_index;
    // y=2 üst kenarlık; seçim değişmemeli.
    app.handle_mouse(mouse_down(5, 2)).unwrap();
    assert_eq!(app.category_index, before);
    assert_eq!(app.focus, PanelFocus::Tool);
}

#[test]
fn mouse_click_accounts_for_scrolled_tool_list() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.terminal_size = Some((100, 30));
    app.focus = PanelFocus::Tool;
    app.category_index = category_index("Sistem ve Kaynak Kullanımı");
    let tool_count = app.filtered_tools().len();
    assert!(tool_count > 5, "kaydırma için yeterli araç olmalı");
    // Seçimi alta indir; ratatui penceresi kayar. Görünür ilk satır
    // artık tool_index - (inner_h - 1) olmalı.
    app.tool_index = tool_count - 1;
    let areas = crate::ui::click_areas((100, 30), false, false, false);
    let inner_h = areas.content_height.saturating_sub(2);
    let offset = crate::ui::list_scroll_offset(app.tool_index, inner_h, tool_count);
    // Görünür ilk satıra tıkla → offset indeksini seçer.
    app.handle_mouse(mouse_down(40, areas.content_top + 1))
        .unwrap();
    assert_eq!(app.tool_index, offset);
}

#[test]
fn mouse_scroll_changes_tool_selection() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.terminal_size = Some((100, 30));
    app.focus = PanelFocus::Tool;
    app.category_index = category_index("Sistem ve Kaynak Kullanımı");
    let before = app.tool_index;
    app.handle_mouse(mouse_scroll_down()).unwrap();
    assert!(app.tool_index > before);
}

#[test]
fn mouse_click_in_narrow_mode_selects_tool_only() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.terminal_size = Some((40, 30));
    app.focus = PanelFocus::Category;
    app.category_index = app.visible_category_indices()[0];
    // Dar modda kategori paneli yok; kenarlık sonrası ilk araç y=3.
    app.handle_mouse(mouse_down(39, 3)).unwrap();
    assert_eq!(app.focus, PanelFocus::Tool);
}

/// Hızlı referans tablosunda fare tıklaması doğru satırı seçmeli.
///
/// Tablo kenarlıksız ve kendi penceresini kaydırır; genel liste eşlemesi
/// (kenarlık + ratatui kaydırması) burada geçerli değildir. Eşleme,
/// çizimle **aynı** tablo yerleşimini kullanmalıdır.
#[test]
fn mouse_click_in_quick_reference_selects_table_row() {
    let mut app = sample_app();
    app.terminal_size = Some((170, 34));
    app.select_commands_tab();
    app.set_commands_mode(CommandsBrowseMode::QuickReference);
    app.commands_filters.clear();
    app.focus = PanelFocus::CommandsList;
    let areas = quick_click_areas(&app, (170, 34));
    // Sekme şeridi + süzgeç satırı + başlık → ilk tablo satırı 3 satır aşağıda.
    let y = areas.commands_quick_top + crate::ui::quick_reference::CHROME_ROWS as u16 + 2;
    app.handle_mouse(mouse_down(120, y)).unwrap();
    assert_eq!(app.focus, PanelFocus::CommandsList);
    assert_eq!(app.commands_entry_index, 2, "tıklanan satır seçilmeli");
}

/// Dar terminalde hızlı referans tablosu mod panelinin **altında** çizilir;
/// fare eşlemesi de aynı yeri görmeli (kayma olmamalı).
#[test]
fn mouse_click_in_narrow_quick_reference_selects_table_row() {
    let mut app = sample_app();
    app.terminal_size = Some((60, 30));
    app.narrow_mode = true;
    app.select_commands_tab();
    app.set_commands_mode(CommandsBrowseMode::QuickReference);
    app.commands_filters.clear();
    app.focus = PanelFocus::CommandsList;
    let areas = quick_click_areas(&app, (60, 30));
    assert!(
        areas.commands_quick_top > areas.content_top,
        "dar modda tablo mod panelinin altında olmalı"
    );
    let y = areas.commands_quick_top + crate::ui::quick_reference::CHROME_ROWS as u16;
    app.handle_mouse(mouse_down(20, y)).unwrap();
    assert_eq!(app.focus, PanelFocus::CommandsList);
    assert_eq!(app.commands_entry_index, 0, "ilk tablo satırı seçilmeli");
}

/// Hızlı referans fare eşlemesi için tıklama alanları (uygulama ile aynı).
fn quick_click_areas(app: &App, size: (u16, u16)) -> crate::ui::ClickAreas {
    crate::ui::click_areas_ex(crate::ui::ClickAreasInput {
        size,
        show_help: app.show_help,
        store_tab: app.tab == Tab::Store,
        commands_tab: app.tab == Tab::Commands,
        tool_detail_side: false,
        actions_count: 0,
        panes: app.pane_widths(),
        secondary_cols: app.pane_secondary_cols(),
        commands_quick: true,
        commands_quick_card: app.commands_quick_card,
        commands_grouped: app.commands_mode.needs_group_column(),
    })
}

#[test]
fn mouse_click_ignores_open_modal() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.terminal_size = Some((100, 30));
    app.focus = PanelFocus::Tool;
    app.modal = modal::Modal::History;
    let before = app.category_index;
    app.handle_mouse(mouse_down(5, 4)).unwrap();
    assert_eq!(app.category_index, before);
    assert_eq!(app.focus, PanelFocus::Tool);
}

#[test]
fn mouse_click_settings_first_row_is_update_not_theme() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.terminal_size = Some((100, 30));
    app.select_settings_tab();
    // İlk Ayarlar satırı (Güncelle) y=3; eski kod kenarlık yüzünden Tema açıyordu.
    app.handle_mouse(mouse_down(40, 3)).unwrap();
    assert_eq!(app.settings_action_index, 0);
    assert_eq!(app.settings_picker, None);
    assert_eq!(app.focus, PanelFocus::Tool);
}

#[test]
fn mouse_click_narrow_theme_picker_selects_theme() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.terminal_size = Some((50, 30));
    app.narrow_mode = true;
    app.select_settings_tab();
    app.open_theme_picker();
    // Açılış odağı ve dizini zaten seçiciyi gösterir; tıklamanın etkisini
    // görmek için odağı listeye al ve ilk satır dışında bir yere tıkla.
    app.focus = PanelFocus::Tool;
    let areas = app.click_areas().expect("boyut biliniyor");
    assert!(!areas.wide);
    let half = (areas.content_height / 2).max(3);
    // Alt yarıda tema paneli; kenarlık sonrası ikinci tema.
    let y = areas.content_top + half + 1 + 1;
    app.handle_mouse(mouse_down(10, y)).unwrap();
    assert_eq!(app.focus, PanelFocus::ThemePicker);
    assert_eq!(app.theme_picker_index, 1);

    // Üst yarı hâlâ eylem listesi: ilk satır (Güncelle) seçiciyi kapatır.
    app.handle_mouse(mouse_down(10, areas.content_top + 1))
        .unwrap();
    assert_eq!(app.settings_action_index, 0);
    assert_eq!(app.settings_picker, None);
}

#[test]
fn mouse_click_wide_picker_column_selects_row_and_actions_stay_clickable() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.terminal_size = Some((120, 30));
    app.select_settings_tab();
    app.open_language_picker();
    // Odak başka yerdeyken tıklama hem satırı seçmeli hem odağı vermeli.
    app.focus = PanelFocus::Tool;
    let areas = app.click_areas().expect("boyut biliniyor");
    assert!(areas.wide);
    let side_start = areas.category_end_x + areas.secondary_width;
    // Sağdaki dil sütununda üçüncü satır (kenarlıktan sonra).
    app.handle_mouse(mouse_down(side_start + 2, areas.content_top + 1 + 2))
        .unwrap();
    assert_eq!(app.language_picker_index, 2);
    assert_eq!(app.focus, PanelFocus::LanguagePicker);
    assert_eq!(app.settings_picker, Some(SettingsPicker::Language));

    // Seçicinin solundaki eylem sütunu: ilk satır (Güncelle) uygulanır.
    app.handle_mouse(mouse_down(side_start - 2, areas.content_top + 1))
        .unwrap();
    assert_eq!(app.settings_action_index, 0);
    assert_eq!(app.settings_picker, None);
    assert_eq!(app.focus, PanelFocus::Tool);
}

#[test]
fn esc_closes_open_settings_picker_with_its_message() {
    let mut app = sample_app();
    app.select_settings_tab();
    for (picker, closed) in [
        (SettingsPicker::Theme, crate::i18n::Msg::ThemeClosed),
        (SettingsPicker::Language, crate::i18n::Msg::LanguageClosed),
    ] {
        match picker {
            SettingsPicker::Theme => app.open_theme_picker(),
            SettingsPicker::Language => app.open_language_picker(),
        }
        app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
        assert_eq!(app.settings_picker, None);
        assert_eq!(app.focus, PanelFocus::Tool);
        assert_eq!(app.tab, Tab::Settings, "ilk Esc yalnız seçiciyi kapatır");
        assert_eq!(app.status_message, app.ui_lang().t(closed));
    }
}

#[test]
fn every_way_out_of_settings_closes_the_picker() {
    type Leave = fn(&mut App);
    let ways_out: [(&str, Leave); 5] = [
        ("Araçlarım", App::select_tools_tab),
        ("Komutlar", App::select_commands_tab),
        ("Mağaza", App::select_store_tab),
        ("sekme satırı", |a| a.set_tab_index(0)),
        ("yukarı ok", |a| a.move_tab_up()),
    ];
    for (name, leave) in ways_out {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.select_settings_tab();
        app.open_language_picker();
        leave(&mut app);
        assert_ne!(app.tab, Tab::Settings, "{name}");
        assert_eq!(app.settings_picker, None, "{name}");
    }
}

#[test]
fn resize_to_narrow_moves_focus_to_tool() {
    let mut app = sample_app();
    app.focus = PanelFocus::Category;
    app.apply_resize(40, 30);
    assert!(app.narrow_mode);
    assert_eq!(app.focus, PanelFocus::Tool);
    assert_eq!(app.terminal_size, Some((40, 30)));
}

#[test]
fn resize_to_wide_keeps_category_focus() {
    let mut app = sample_app();
    app.focus = PanelFocus::Category;
    app.apply_resize(100, 30);
    assert!(!app.narrow_mode);
    assert_eq!(app.focus, PanelFocus::Category);
    assert_eq!(app.terminal_size, Some((100, 30)));
}

#[test]
fn keyboard_navigation_still_works_in_narrow_terminal() {
    let mut app = sample_app();
    app.apply_resize(40, 30);
    assert_eq!(app.focus, PanelFocus::Tool);
    // `h`/`←` dar modda odak değiştirmez.
    app.handle_key(key(crossterm::event::KeyCode::Left))
        .unwrap();
    assert_eq!(app.focus, PanelFocus::Tool);
    assert!(app.status_message.contains("gizli"));
    // `j`/`↓` arak listesinde gezinir.
    app.handle_key(key(crossterm::event::KeyCode::Down))
        .unwrap();
    assert_eq!(app.focus, PanelFocus::Tool);
}

#[test]
fn store_tab_enter_on_package_manager_entry_asks_for_confirmation() {
    let mut app = sample_app();
    app.store_status
        .insert("aider".into(), crate::detection::InstalledStatus::Missing);
    app.handle_key(typed('m')).unwrap();
    assert_eq!(app.tab, Tab::Store, "mağaza sekmesi seçili olmalı");
    assert!(matches!(app.modal, modal::Modal::None));
    // AI kategorisinde aider (pipx) — sıra değişse bile id ile seç.
    let apps = app.filtered_store_apps();
    let idx = apps
        .iter()
        .position(|e| e.id == "aider")
        .expect("aider AI kategorisinde olmalı");
    app.store_app_index = idx;
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    match &app.modal {
        modal::Modal::Confirm {
            question,
            action: modal::ConfirmAction::InstallStoreApp { id, .. },
        } => {
            assert_eq!(id, "aider");
            assert!(
                question.contains("pipx") && question.contains("aider-chat"),
                "soru: {question}"
            );
        }
        other => panic!("onay ekranı bekleniyordu: {other:?}"),
    }
    assert!(
        app.install_job.is_none(),
        "onaydan önce kurulum başlamamalı"
    );
}

#[test]
fn store_tab_enter_on_manual_entry_shows_instructions_without_installing() {
    let mut app = sample_app();
    app.handle_key(typed('m')).unwrap();
    // AI kategorisinde hâlâ manual olan bir kayıt seç (goose).
    let apps = app.filtered_store_apps();
    let goose_idx = apps
        .iter()
        .position(|e| e.id == "goose")
        .expect("goose manual kalmalı");
    app.store_app_index = goose_idx;
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    match &app.modal {
        modal::Modal::StoreManualMenu { id, options, .. } => {
            assert_eq!(id, "goose");
            assert!(!options.is_empty(), "resmî seçenek beklenirdi: {options:?}");
            assert!(
                options.iter().any(|o| {
                    o.kind == crate::store::manual_options::ManualInstallKind::OpenUrl
                }),
                "{options:?}"
            );
        }
        other => panic!("manuel seçenek modalı beklenirdi (kurulum onayı değil): {other:?}"),
    }
    assert!(
        !app.status_message.contains("block.github.io/goose/docs"),
        "uzun talimat durum satırına dökülmemeli: {}",
        app.status_message
    );
    assert!(app.install_job.is_none(), "kurulum başlatılmamalı");
}

#[test]
fn store_tab_enter_on_installable_entry_asks_for_confirmation() {
    let mut app = sample_app();
    // Host’ta ripgrep kurulu olsa bile “kurulmamış” varsay — Install onayı.
    app.store_status
        .insert("ripgrep".into(), crate::detection::InstalledStatus::Missing);
    app.handle_key(typed('m')).unwrap();
    // Mağaza kategori paneline geç: "Dosya ve Arama"
    // (AI → Git → Dosya ve Arama).
    app.handle_key(key(crossterm::event::KeyCode::Left))
        .unwrap();
    assert_eq!(app.focus, PanelFocus::StoreCategory);
    app.handle_key(typed('j')).unwrap();
    app.handle_key(typed('j')).unwrap();
    assert_eq!(app.selected_store_category(), "Dosya ve Arama");
    // Uygulama listesine geç ve ripgrep’i id ile seç (sıra değişebilir).
    app.handle_key(typed('l')).unwrap();
    assert_eq!(app.focus, PanelFocus::StoreApp);
    let apps = app.filtered_store_apps();
    let pos = apps
        .iter()
        .position(|e| e.id == "ripgrep")
        .expect("ripgrep");
    app.store_app_index = pos;
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    match &app.modal {
        modal::Modal::Confirm {
            question,
            action: modal::ConfirmAction::InstallStoreApp { id, .. },
        } => {
            assert!(question.contains("SHA-256"), "soru: {question}");
            assert_eq!(id, "ripgrep");
        }
        other => panic!("onay ekranı bekleniyordu: {other:?}"),
    }
}

#[test]
fn store_enter_on_installed_opens_menu_not_reinstall() {
    let mut app = sample_app();
    app.select_store_tab();
    if let Some(idx) = STORE_CATEGORIES.iter().position(|c| *c == "Dosya ve Arama") {
        app.store_category_index = idx;
    }
    let apps = app.filtered_store_apps();
    let pos = apps
        .iter()
        .position(|e| e.id == "ripgrep")
        .expect("ripgrep");
    app.store_app_index = pos;
    app.store_status.insert(
        "ripgrep".into(),
        crate::detection::InstalledStatus::Installed,
    );
    app.select_store_app();
    match &app.modal {
        modal::Modal::StoreInstalledMenu { id, index, .. } => {
            assert_eq!(id, "ripgrep");
            assert_eq!(*index, 0);
        }
        other => panic!("kurulu menü beklenirdi: {other:?}"),
    }
    // Enter → kaldırma onayı
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    match &app.modal {
        modal::Modal::Confirm {
            action: modal::ConfirmAction::UninstallStoreApp { id, .. },
            ..
        } => assert_eq!(id, "ripgrep"),
        other => panic!("kaldırma onayı beklenirdi: {other:?}"),
    }
}

#[test]
fn store_enter_on_manual_opens_options_modal_not_status_dump() {
    let mut app = sample_app();
    app.select_store_tab();
    if let Some(idx) = STORE_CATEGORIES.iter().position(|c| *c == "AI") {
        app.store_category_index = idx;
    }
    let apps = app.filtered_store_apps();
    let pos = apps
        .iter()
        .position(|e| e.id == "oh-my-pi")
        .expect("oh-my-pi");
    app.store_app_index = pos;
    app.store_status.insert(
        "oh-my-pi".into(),
        crate::detection::InstalledStatus::Missing,
    );
    app.select_store_app();
    match &app.modal {
        modal::Modal::StoreManualMenu {
            id, index, options, ..
        } => {
            assert_eq!(id, "oh-my-pi");
            assert_eq!(*index, 0);
            assert!(
                options.len() >= 3,
                "yapılandırılmış seçenek beklenirdi: {options:?}"
            );
            assert!(
                options.iter().any(|o| o.label.starts_with("Bun")),
                "{options:?}"
            );
            assert!(
                options.iter().any(|o| {
                    o.kind == crate::store::manual_options::ManualInstallKind::OpenUrl
                }),
                "{options:?}"
            );
        }
        other => panic!("manuel kurulum menüsü beklenirdi: {other:?}"),
    }
    // Uzun install_notes durum satırına dökülmemeli.
    assert!(
        !app.status_message.contains("bun install -g"),
        "durum satırı komut duvarı olmamalı: {}",
        app.status_message
    );
    assert!(
        app.status_message.len() < 120,
        "durum satırı kısa kalmalı: {}",
        app.status_message
    );

    // Enter on first command option → readable command modal
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    match &app.modal {
        modal::Modal::StoreManualCommand {
            id, command, label, ..
        } => {
            assert_eq!(id, "oh-my-pi");
            assert!(label.starts_with("Bun"), "{label}");
            assert!(command.contains("bun install"), "{command}");
        }
        other => panic!("komut modalı beklenirdi: {other:?}"),
    }
    // Esc → menüye dönüş
    app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
    assert!(
        matches!(app.modal, modal::Modal::StoreManualMenu { .. }),
        "{:?}",
        app.modal
    );
}

#[test]
fn theme_enter_opens_side_panel_instead_of_cycling() {
    let mut app = sample_app();
    let before = app.ui_theme();
    app.select_settings_tab();
    app.settings_action_index = 4;
    app.focus = PanelFocus::Tool;
    app.activate_settings_action();
    assert_eq!(app.settings_picker, Some(SettingsPicker::Theme));
    assert_eq!(app.focus, PanelFocus::ThemePicker);
    assert_eq!(app.ui_theme(), before, "Enter temayı hemen değiştirmemeli");
    // Seçici satırını sonraki temaya alıp uygula.
    app.theme_picker_index = before.next().index();
    app.apply_theme_at_picker_index().unwrap();
    assert_eq!(app.ui_theme(), before.next());
}

#[test]
fn language_picker_persists_and_switches_ui_strings() {
    let mut app = sample_app();
    assert_eq!(app.ui_lang(), crate::i18n::Language::TR);
    app.select_settings_tab();
    app.settings_action_index = 5;
    app.focus = PanelFocus::Tool;
    app.activate_settings_action();
    assert_eq!(app.settings_picker, Some(SettingsPicker::Language));
    assert_eq!(app.focus, PanelFocus::LanguagePicker);
    app.language_picker_index = crate::i18n::Language::parse("en").index();
    app.apply_language_at_picker_index().unwrap();
    assert_eq!(app.ui_lang(), crate::i18n::Language::parse("en"));
    assert_eq!(app.state.file.prefs.language.as_deref(), Some("en"));
    assert_eq!(app.ui_lang().t(crate::i18n::Msg::Settings), "Settings");
    // Dil paneli açıkken tema paneli açılırsa dil kapanır.
    app.open_theme_picker();
    assert_eq!(app.settings_picker, Some(SettingsPicker::Theme));
}

#[test]
fn focused_panel_resize_is_per_screen_without_bleed() {
    let mut app = sample_app();
    // Kurulu sekmesi yalnızca kurulu araç varken görünür; makinedeki
    // PATH'e bağlı kalmamak için tüm araçları kurulu say.
    mark_all_installed(&mut app);
    assert_eq!(
        app.pane_widths().tabs,
        crate::ui::SECONDARY_PANEL_WIDTH_DEFAULT
    );
    assert_eq!(app.pane_widths().list, crate::ui::LIST_PANEL_WIDTH_DEFAULT);

    // Mağaza: uygulama listesine odaklanıp listeyi büyüt.
    app.select_store_tab();
    app.focus = PanelFocus::StoreApp;
    let before_list = app.pane_widths().list;
    app.handle_key(typed('=')).unwrap();
    assert_eq!(
        app.state.file.prefs.pane_sizes.store.list,
        Some(before_list + 1)
    );
    assert!(
        app.state.file.prefs.pane_sizes.tools.list.is_none(),
        "Mağaza boyutu Kurulu'ya sızmamalı"
    );

    // Kurulu: sekme sütununu küçült — Mağaza listesi değişmez.
    app.set_tab_index(0);
    app.focus = PanelFocus::Category;
    let tools_tabs = app.pane_widths().tabs;
    app.handle_key(typed('-')).unwrap();
    assert_eq!(
        app.state.file.prefs.pane_sizes.tools.tabs,
        Some(tools_tabs - 1)
    );
    assert_eq!(
        app.state.file.prefs.pane_sizes.store.list,
        Some(before_list + 1)
    );

    // `[` / `]` artık boyutlandırmaz.
    let tabs_now = app.pane_widths().tabs;
    app.handle_key(typed(']')).unwrap();
    assert_eq!(app.pane_widths().tabs, tabs_now);
}

#[test]
fn tab_and_shift_tab_wrap_focus_without_resetting_selection() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.focus = PanelFocus::Category;
    app.tool_index = 2;
    let selected = app.selected_tool().map(|e| e.id.clone());

    app.handle_key(key(crossterm::event::KeyCode::Tab)).unwrap();
    assert_eq!(app.focus, PanelFocus::Tool);
    assert_eq!(app.selected_tool().map(|e| e.id.clone()), selected);

    // Tool'dan Tab → (aksiyon yoksa) başa sarar: Category.
    app.handle_key(key(crossterm::event::KeyCode::Tab)).unwrap();
    assert_eq!(app.focus, PanelFocus::Category);
    assert_eq!(app.tool_index, 2);

    app.handle_key(key(crossterm::event::KeyCode::BackTab))
        .unwrap();
    assert_eq!(app.focus, PanelFocus::Tool);

    // Sınırda geri bildirim.
    app.focus = PanelFocus::Category;
    for _ in 0..40 {
        app.handle_key(typed('-')).unwrap();
    }
    assert!(
        app.status_message.contains("en küçük") || app.status_message.contains("genişlik"),
        "{}",
        app.status_message
    );
    assert_eq!(app.pane_widths().tabs, crate::ui::TABS_PANEL_WIDTH_MIN);
}

#[test]
fn store_tab_is_followed_by_settings_in_the_category_list() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.focus = PanelFocus::Category;
    let visible = app.visible_category_indices();
    app.category_index = *visible.last().expect("görünür kategori");
    app.handle_key(typed('j')).unwrap();
    assert_eq!(app.tab, Tab::Commands, "önce Komut Rehberi");
    assert_eq!(app.selected_tab_index(), visible.len());
    app.handle_key(typed('j')).unwrap();
    assert_eq!(app.tab, Tab::Store);
    assert_ne!(app.tab, Tab::Commands);
    assert_eq!(app.selected_tab_index(), visible.len() + 1);
    app.handle_key(typed('j')).unwrap();
    assert_eq!(app.tab, Tab::Settings);
    assert_eq!(app.selected_tab_index(), visible.len() + 2);
    app.handle_key(typed('k')).unwrap();
    assert_eq!(app.tab, Tab::Store);
    assert_ne!(app.tab, Tab::Settings);
}

#[test]
fn hide_command_drafts_filters_bank_lists() {
    let mut app = sample_app();
    app.select_commands_tab();
    // Hızlı referans: kategoriye bağlı olmadan tüm banka listelenir.
    app.set_commands_mode(crate::commands::CommandsBrowseMode::QuickReference);
    let before = app.filtered_bank_commands().len();
    assert!(before > 0);
    let drafts_visible = app
        .filtered_bank_commands()
        .iter()
        .filter(|c| c.verification.status == crate::commands::VerificationStatus::Draft)
        .count();
    assert!(drafts_visible > 0, "hızlı ref’te draft görünür olmalı");
    app.state.file.prefs.hide_command_drafts = true;
    let after = app.filtered_bank_commands().len();
    assert_eq!(after, before - drafts_visible);
    assert!(app
        .filtered_bank_commands()
        .iter()
        .all(|c| c.verification.status != crate::commands::VerificationStatus::Draft));
}

#[test]
fn commands_tab_keeps_bank_and_local_kinds_distinct() {
    let mut app = sample_app();
    app.select_commands_tab();
    assert_eq!(app.tab, Tab::Commands);
    assert_ne!(app.tab, Tab::Store);
    assert_eq!(app.commands_bank.kind, crate::commands::BANK_KIND);
    assert_eq!(app.commands_local.kind, crate::commands::LOCAL_KIND);
    assert_ne!(app.commands_bank.kind, app.commands_local.kind);
    assert!(!app.commands_bank.commands.is_empty());
    // PATH varlığı bank verification yükseltmez.
    for ent in &app.commands_local.entries {
        if let Some(id) = &ent.bank_id {
            let bank = app.commands_bank.find_by_id_or_name(id).unwrap();
            assert_ne!(
                format!("{:?}", bank.verification.status),
                "inherited-from-path"
            );
        }
    }
    app.set_commands_mode(crate::commands::CommandsBrowseMode::SystemPath);
    app.show_selected_command_info();
    assert!(
        app.status_message.contains("nova-local-commands")
            || app.status_message.contains("PATH")
            || app.status_message.contains("Cihazda")
            || app.status_message.contains("eşleşen"),
        "local status: {}",
        app.status_message
    );
}

#[test]
fn store_tab_focus_chain_moves_between_three_panels() {
    let mut app = sample_app();
    app.handle_key(typed('m')).unwrap();
    // `m` uygulama listesine odaklanır.
    assert_eq!(app.focus, PanelFocus::StoreApp);
    // Sola: mağaza kategorileri, sonra sekme listesi.
    app.handle_key(typed('h')).unwrap();
    assert_eq!(app.focus, PanelFocus::StoreCategory);
    app.handle_key(typed('h')).unwrap();
    assert_eq!(app.focus, PanelFocus::Category);
    // Sağa: tekrar mağaza kategorileri ve uygulamalar.
    app.handle_key(typed('l')).unwrap();
    assert_eq!(app.focus, PanelFocus::StoreCategory);
    app.handle_key(typed('l')).unwrap();
    assert_eq!(app.focus, PanelFocus::StoreApp);
    // En sağdaki panelde `l` odakı daha ileri taşımaz.
    app.handle_key(typed('l')).unwrap();
    assert_eq!(app.focus, PanelFocus::StoreApp);
}

#[test]
fn store_tab_search_filters_store_apps() {
    let mut app = sample_app();
    app.handle_key(typed('m')).unwrap();
    app.handle_key(typed('/')).unwrap();
    assert!(app.search_active);
    for c in "fzf".chars() {
        app.handle_key(typed(c)).unwrap();
    }
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    let apps = app.filtered_store_apps();
    assert!(!apps.is_empty());
    assert!(apps.iter().any(|e| e.id == "fzf"), "sonuçlar: {apps:?}");
    assert!(
        app.status_message.contains("sonuç"),
        "mesaj: {}",
        app.status_message
    );
}

#[test]
fn store_tab_leaving_returns_to_tool_categories() {
    let mut app = sample_app();
    app.handle_key(typed('m')).unwrap();
    assert_eq!(app.tab, Tab::Store);
    // Sekme listesine dön ve yukarı hareketle mağazadan çık.
    app.handle_key(typed('h')).unwrap();
    app.handle_key(typed('h')).unwrap();
    assert_eq!(app.focus, PanelFocus::Category);
    app.handle_key(typed('k')).unwrap();
    // Mağaza → Komut Rehberi (araç kategorilerinden hemen önce).
    assert_eq!(app.tab, Tab::Commands);
    assert_ne!(app.tab, Tab::Store);
    app.handle_key(typed('k')).unwrap();
    assert_ne!(app.tab, Tab::Commands);
    // Araç listesi yeniden çizilir; odak zinciri iki panele döner.
    app.handle_key(typed('l')).unwrap();
    assert_eq!(app.focus, PanelFocus::Tool);
}

#[test]
fn store_tab_u_key_starts_live_version_check() {
    let mut app = sample_app();
    app.store_release_provider = Arc::new(FakeProvider::succeeding("9.9.9"));
    app.handle_key(typed('m')).unwrap();
    app.handle_key(typed('U')).unwrap();
    assert!(app.store_check_job.is_some(), "canlı denetim başlamalı");
    // Nova'nın kendi güncelleme ekranı açılmamalı.
    assert!(matches!(app.modal, modal::Modal::None));
}

#[test]
fn tool_tab_u_key_still_opens_nova_update_check() {
    let mut app = sample_app();
    app.handle_key(typed('u')).unwrap();
    assert!(matches!(app.modal, modal::Modal::UpdateCheck { .. }));
    // Artık Idle'da kalmaz; denetim hemen çalışır ve durum satırı dolar.
    match &app.modal {
        modal::Modal::UpdateCheck {
            status: modal::UpdateStatus::Done,
            check: Some(UpdateCheck::NoPublishedRelease { .. }),
            ..
        } => {}
        other => panic!("beklenen Done+NoPublishedRelease, geldi: {other:?}"),
    }
    assert!(
        app.status_message.contains("ikili yayını yok")
            || app.status_message.contains("cargo rebuild"),
        "mesaj: {}",
        app.status_message
    );
}

#[test]
fn settings_commands_bank_refresh_keeps_embedded_when_remote_skipped() {
    let mut app = sample_app();
    let before_sha = app.commands_bank.content_sha256.clone();
    let before_n = app.commands_bank.commands.len();
    app.select_settings_tab();
    app.settings_action_index = 2;
    app.focus = PanelFocus::Tool;
    app.activate_settings_action();
    assert_eq!(app.commands_bank.kind, crate::commands::BANK_KIND);
    assert_eq!(app.commands_bank.content_sha256, before_sha);
    assert_eq!(app.commands_bank.commands.len(), before_n);
    assert!(
        app.status_message.contains("Releases")
            || app.status_message.contains("imzasız main")
            || app.status_message.contains("test:"),
        "mesaj: {}",
        app.status_message
    );
    // Mağaza kind sızmamalı.
    assert!(!app.commands_bank.kind.contains("store"));
}

#[test]
fn ayarlar_guncelle_reports_no_release_and_status() {
    let mut app = sample_app();
    app.select_settings_tab();
    app.settings_action_index = 0;
    app.focus = PanelFocus::Tool;
    app.activate_settings_action();
    match &app.modal {
        modal::Modal::UpdateCheck {
            status: modal::UpdateStatus::Done,
            check: Some(UpdateCheck::NoPublishedRelease { current }),
            error: None,
        } => {
            assert_eq!(current.to_string(), "0.1.0");
        }
        other => panic!("beklenen yayın-yok sonucu, geldi: {other:?}"),
    }
    assert!(
        app.status_message.contains("ikili yayını yok"),
        "mesaj: {}",
        app.status_message
    );
}

#[test]
fn nova_update_check_reports_available_and_up_to_date() {
    let release = crate::update::GitHubRelease {
        tag_name: "v0.2.0".into(),
        version: crate::update::Version::parse("0.2.0").unwrap(),
        body: "tema".into(),
        html_url: "https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.2.0".into(),
        draft: false,
        prerelease: false,
        asset_name: Some("nova-x86_64-unknown-linux-gnu.tar.gz".into()),
        download_url: Some(
            "https://github.com/Teknoloji-Filozoflari/Nova/releases/download/v0.2.0/nova.tar.gz"
                .into(),
        ),
        checksums_url: None,
    };

    let mut app = sample_app();
    app.update_provider = Arc::new(FakeNovaUpdateProvider {
        current: crate::update::Version::parse("0.1.0").unwrap(),
        latest: Ok(Some(release.clone())),
    });
    app.start_nova_update_check();
    match &app.modal {
        modal::Modal::UpdateCheck {
            check: Some(UpdateCheck::UpdateAvailable { latest, .. }),
            ..
        } => assert_eq!(latest.to_string(), "0.2.0"),
        other => panic!("beklenen UpdateAvailable, geldi: {other:?}"),
    }
    assert!(
        app.status_message.contains("Yeni Nova sürümü"),
        "mesaj: {}",
        app.status_message
    );

    app.update_provider = Arc::new(FakeNovaUpdateProvider {
        current: crate::update::Version::parse("0.2.0").unwrap(),
        latest: Ok(Some(release)),
    });
    app.run_nova_update_check();
    match &app.modal {
        modal::Modal::UpdateCheck {
            check: Some(UpdateCheck::UpToDate { current }),
            ..
        } => assert_eq!(current.to_string(), "0.2.0"),
        other => panic!("beklenen UpToDate, geldi: {other:?}"),
    }
    assert!(
        app.status_message.contains("güncel"),
        "mesaj: {}",
        app.status_message
    );
}

#[test]
fn nova_update_check_reports_error_on_provider_failure() {
    let mut app = sample_app();
    app.update_provider = Arc::new(FakeNovaUpdateProvider {
        current: crate::update::Version::parse("0.1.0").unwrap(),
        latest: Err("ağ yok".into()),
    });
    app.start_nova_update_check();
    match &app.modal {
        modal::Modal::UpdateCheck {
            status: modal::UpdateStatus::Done,
            check: Some(UpdateCheck::Error(msg)),
            error: Some(err),
        } => {
            assert!(msg.contains("ağ yok"));
            assert!(err.contains("ağ yok"));
        }
        other => panic!("beklenen Error, geldi: {other:?}"),
    }
    assert!(
        app.status_message.contains("başarısız"),
        "mesaj: {}",
        app.status_message
    );
}

fn write_fake_nova_binary(tag: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "nova-app-restart-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bin = dir.join("nova");
    std::fs::write(&bin, b"#!/bin/sh\necho nova\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&bin).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&bin, perms).unwrap();
    }
    (dir, bin)
}

#[test]
fn nova_update_success_schedules_self_restart() {
    let mut app = sample_app();
    let (dir, bin) = write_fake_nova_binary("ok");
    let (tx, _progress_tx) = app.begin_job(
        crate::progress::JobKind::NovaRelease,
        "Nova test".into(),
        "test".into(),
        "nova".into(),
        "Nova".into(),
        false,
    );
    tx.send(JobResult::Nova(Ok(crate::update::UpdateOutcome {
        version: crate::update::Version::parse("0.2.0").unwrap(),
        install_dir: dir.clone(),
        binary_path: bin.clone(),
        summary: "kuruldu".into(),
    })))
    .unwrap();
    app.poll_install();
    assert!(!app.running, "güncelleme sonrası döngü kapanmalı");
    assert_eq!(app.pending_self_restart.as_ref(), Some(&bin));
    assert!(
        app.status_message.contains("Yeniden başlatılıyor"),
        "mesaj: {}",
        app.status_message
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nova_update_success_keeps_session_when_restart_binary_missing() {
    let mut app = sample_app();
    let missing = std::env::temp_dir().join(format!(
        "nova-missing-restart-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let (tx, _progress_tx) = app.begin_job(
        crate::progress::JobKind::NovaRelease,
        "Nova test".into(),
        "test".into(),
        "nova".into(),
        "Nova".into(),
        false,
    );
    tx.send(JobResult::Nova(Ok(crate::update::UpdateOutcome {
        version: crate::update::Version::parse("0.2.0").unwrap(),
        install_dir: missing.parent().unwrap().to_path_buf(),
        binary_path: missing,
        summary: "kuruldu".into(),
    })))
    .unwrap();
    app.poll_install();
    assert!(app.running, "bozuk restart oturumu kapatmamalı");
    assert!(app.pending_self_restart.is_none());
    assert!(
        app.status_message.contains("Otomatik yeniden başlatma"),
        "mesaj: {}",
        app.status_message
    );
}

#[test]
fn update_modal_enter_on_idle_like_state_retries_check() {
    let mut app = sample_app();
    app.modal = modal::Modal::UpdateCheck {
        status: modal::UpdateStatus::Idle,
        check: None,
        error: None,
    };
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    match &app.modal {
        modal::Modal::UpdateCheck {
            status: modal::UpdateStatus::Done,
            check: Some(UpdateCheck::NoPublishedRelease { .. }),
            ..
        } => {}
        other => panic!("Enter denetimi çalıştırmalıydı, geldi: {other:?}"),
    }
}

#[test]
fn start_store_install_refuses_manual_entries() {
    let mut app = sample_app();
    // curl|bash kayıtları bilerek `manual` kalır (ör. plandex).
    app.start_store_install("plandex");
    assert!(app.install_job.is_none());
    match &app.modal {
        modal::Modal::StoreManualMenu { id, .. } => assert_eq!(id, "plandex"),
        other => panic!("manuel seçenek modalı beklenirdi: {other:?}"),
    }
    assert!(
        app.status_message.contains("Nova")
            || app.status_message.to_lowercase().contains("kurulum"),
        "mesaj: {}",
        app.status_message
    );
    assert!(
        !app.status_message.contains('\n') && app.status_message.len() < 160,
        "durum satırı kısa kalmalı: {}",
        app.status_message
    );
}

#[test]
fn start_store_install_reports_unknown_ids() {
    let mut app = sample_app();
    app.start_store_install("boyle-bir-uygulama-yok");
    assert!(app.install_job.is_none());
    assert!(
        app.status_message.contains("bulunamadı"),
        "mesaj: {}",
        app.status_message
    );
}

/// Canlı sürüm denetimi için sahte sağlayıcı.
struct FakeProvider {
    releases: std::sync::Mutex<BTreeMap<String, Result<ResolvedRelease, String>>>,
    calls: std::sync::atomic::AtomicUsize,
    fallback: Option<Result<ResolvedRelease, String>>,
}

impl FakeProvider {
    fn new(releases: Vec<(String, Result<ResolvedRelease, String>)>) -> Self {
        Self {
            releases: std::sync::Mutex::new(releases.into_iter().collect()),
            calls: std::sync::atomic::AtomicUsize::new(0),
            fallback: None,
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Her depo için aynı başarılı sonucu döndüren sahte sağlayıcı.
    fn succeeding(version: &str) -> Self {
        let release = resolved(version);
        Self {
            releases: std::sync::Mutex::new(BTreeMap::new()),
            calls: std::sync::atomic::AtomicUsize::new(0),
            fallback: Some(Ok(release)),
        }
    }
}

impl ReleaseProvider for FakeProvider {
    fn resolve(
        &self,
        source: &crate::store::manifest::ReleaseSource,
        _etag: Option<&str>,
    ) -> Result<crate::store::manifest::ConditionalRelease, String> {
        self.calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // Depo adını kimlik olarak kullanırız: testler tek uygulama için
        // çalışır.
        let key = source.repo.clone();
        let result = match self.releases.lock().unwrap().get(&key) {
            Some(Ok(release)) => Ok(release.clone()),
            Some(Err(e)) => Err(e.clone()),
            None => match &self.fallback {
                Some(Ok(release)) => Ok(release.clone()),
                Some(Err(e)) => Err(e.clone()),
                None => Err("bilinmeyen depo".into()),
            },
        };
        result.map(
            |release| crate::store::manifest::ConditionalRelease::Fresh {
                release,
                etag: None,
            },
        )
    }
}

fn resolved(version: &str) -> ResolvedRelease {
    ResolvedRelease {
        version: version.into(),
        download_url: format!("https://example.org/{version}.tar.gz"),
        checksum: "c".repeat(64),
        checksum_url: format!("https://example.org/{version}.sha256"),
    }
}

/// Arka plandaki denetimin bitmesini bekler.
fn wait_for_store_check(app: &mut App) {
    for _ in 0..400 {
        app.poll_store_check();
        if app.store_check_job.is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Testlere özel, çakışmayan önbellek dosyası.
fn test_cache_path(tag: &str) -> PathBuf {
    let dir = crate::store::test_store_dir();
    let path = dir.join(format!("manifest-cache-{tag}.toml"));
    let _ = std::fs::remove_file(&path);
    path
}

fn quiet_pm_probe(app: &mut App) {
    app.store_outdated_override = Some(host::OutdatedPackages::empty());
}

#[test]
fn store_update_check_finds_newer_versions() {
    let cache_path = test_cache_path("yeni");
    let mut app = sample_app();
    quiet_pm_probe(&mut app);
    // Mesaj yalnız kurulu uygulamaları sayar: CI'da rg kurulu olmayabilir.
    app.store_status.insert(
        "ripgrep".into(),
        crate::detection::InstalledStatus::Installed,
    );
    app.store_cache_path = Some(cache_path.clone());
    app.store_release_provider = Arc::new(FakeProvider::new(vec![(
        "BurntSushi/ripgrep".into(),
        Ok(resolved("99.0.0")),
    )]));

    app.check_store_updates();
    wait_for_store_check(&mut app);

    let release = app.store_update_for("ripgrep").expect("çözüm bulunmalı");
    assert_eq!(release.version, "99.0.0");
    assert!(
        app.status_message.contains("güncellemesi var")
            && app.status_message.contains("99.0.0")
            && app.status_message.contains("Güncelleme merkezi"),
        "mesaj: {}",
        app.status_message
    );
    // Diğer depolar sahte sağlayıcıda çözülemez; hata olarak raporlanır.
    assert!(
        app.store_check_errors.contains_key("fzf"),
        "çözülemeyen depolar hata olarak görünmeli"
    );
    let _ = std::fs::remove_file(&cache_path);
}

#[test]
fn store_update_check_reports_unreachable_repos() {
    let cache_path = test_cache_path("hata");
    let mut app = sample_app();
    quiet_pm_probe(&mut app);
    // Mesaj yalnız kurulu uygulamaları sayar: CI'da rg kurulu olmayabilir.
    app.store_status.insert(
        "ripgrep".into(),
        crate::detection::InstalledStatus::Installed,
    );
    app.store_cache_path = Some(cache_path.clone());
    app.store_release_provider = Arc::new(FakeProvider::new(vec![(
        "BurntSushi/ripgrep".into(),
        Err("ağ hatası".into()),
    )]));

    app.check_store_updates();
    wait_for_store_check(&mut app);

    assert!(app.store_update_for("ripgrep").is_none());
    assert!(
        app.store_check_errors.contains_key("ripgrep"),
        "hata kaydedilmeli"
    );
    assert!(
        app.status_message.contains("öğrenilemedi"),
        "mesaj: {}",
        app.status_message
    );
    let _ = std::fs::remove_file(&cache_path);
}

#[test]
fn store_update_check_uses_the_cache_without_network() {
    let cache_path = test_cache_path("onbellek");
    let mut app = sample_app();
    quiet_pm_probe(&mut app);
    let provider = Arc::new(FakeProvider::succeeding("99.0.0"));
    app.store_release_provider = provider.clone();
    app.store_cache_path = Some(cache_path.clone());

    app.check_store_updates();
    wait_for_store_check(&mut app);
    let first_calls = provider.calls();
    assert!(first_calls > 0, "ilk denetim ağa çıkmalı");

    // İkinci denetim taze önbellekten okumalı; sağlayıcıya gitmemeli.
    let mut app2 = sample_app();
    quiet_pm_probe(&mut app2);
    app2.store_release_provider = provider.clone();
    app2.store_cache_path = Some(cache_path.clone());
    app2.check_store_updates();
    wait_for_store_check(&mut app2);
    assert_eq!(provider.calls(), first_calls, "önbellek kullanılmalıydı");
    assert_eq!(
        app2.store_update_for("ripgrep").map(|r| r.version.clone()),
        Some("99.0.0".to_string())
    );

    let _ = std::fs::remove_file(&cache_path);
}

#[test]
fn store_update_without_a_resolved_version_is_refused() {
    let mut app = sample_app();
    app.start_store_update("ripgrep");
    assert!(app.install_job.is_none());
    assert!(
        app.status_message.contains("denetle"),
        "mesaj: {}",
        app.status_message
    );
}

/// Koşullu istekte alınan `ETag`'i kaydeden sahte sağlayıcı.
struct EtagProvider {
    seen: std::sync::Mutex<Vec<Option<String>>>,
}

impl EtagProvider {
    fn new() -> Self {
        Self {
            seen: std::sync::Mutex::new(Vec::new()),
        }
    }
}

impl ReleaseProvider for EtagProvider {
    fn resolve(
        &self,
        _source: &crate::store::manifest::ReleaseSource,
        etag: Option<&str>,
    ) -> Result<crate::store::manifest::ConditionalRelease, String> {
        self.seen.lock().unwrap().push(etag.map(str::to_string));
        Ok(crate::store::manifest::ConditionalRelease::Fresh {
            release: resolved("1.0.0"),
            etag: Some("W/\"v1\"".into()),
        })
    }
}

#[test]
fn stale_cache_is_revalidated_with_the_etag() {
    let cache_path = test_cache_path("etag");
    let mut app = sample_app();
    quiet_pm_probe(&mut app);
    let provider = Arc::new(EtagProvider::new());
    app.store_release_provider = provider.clone();
    app.store_cache_path = Some(cache_path.clone());

    // İlk denetim: önbellek boş, koşullu istek yapılmaz.
    app.check_store_updates();
    wait_for_store_check(&mut app);
    assert_eq!(
        provider.seen.lock().unwrap().first().cloned().flatten(),
        None,
        "ilk denetimde ETag yoktur"
    );

    // Önbelleği bayatlat: `checked_at` eskiye çekilir.
    let mut cache = manifest::load_cache(&cache_path);
    for entry in cache.entries.values_mut() {
        entry.checked_at = 0;
    }
    manifest::save_cache(&cache_path, &cache).unwrap();

    // İkinci denetim: bayat önbellek, koşullu istek atılmalı.
    let mut app2 = sample_app();
    quiet_pm_probe(&mut app2);
    app2.store_release_provider = provider.clone();
    app2.store_cache_path = Some(cache_path.clone());
    app2.check_store_updates();
    wait_for_store_check(&mut app2);

    let seen = provider.seen.lock().unwrap().clone();
    // Her denetim, canlı `release` kaynağı olan uygulamalar kadar çağrı yapar.
    let tracked = app
        .store
        .entries()
        .iter()
        .filter(|e| {
            crate::store::CpuArch::host().is_none_or(|a| e.supports_arch(a))
                && e.release.as_ref().is_some_and(|r| r.tracks_releases())
        })
        .count();
    assert!(tracked > 0, "canlı takip edilen uygulama olmalı");
    assert!(
        seen.len() >= tracked * 2,
        "iki denetim de çağrı yapmalı: {} (tracked={tracked})",
        seen.len()
    );
    // İlk denetim koşullu değildir (önbellek boş).
    assert!(
        seen[..tracked].iter().all(|e| e.is_none()),
        "ilk denetimde ETag gönderilmemeli"
    );
    // İkinci denetim bayat önbelleği ETag ile doğrular.
    assert!(
        seen[tracked..]
            .iter()
            .all(|e| e.as_deref() == Some("W/\"v1\"")),
        "bayat önbellek ETag ile doğrulanmalı: {:?}",
        &seen[tracked..]
    );

    let _ = std::fs::remove_file(&cache_path);
}

#[test]
fn store_u_discovers_package_manager_updates() {
    let cache_path = test_cache_path("pm-u");
    let mut app = sample_app();
    app.store_cache_path = Some(cache_path.clone());
    // GitHub tarafını sessizleştir; yalnızca PM yolunu ölç.
    app.store_release_provider = Arc::new(FakeProvider::new(vec![]));
    app.store_host_tools_override = Some(host::HostTools::from_flags(
        true, false, false, false, false,
    ));
    app.store_status
        .insert("htop".into(), crate::detection::InstalledStatus::Installed);
    let mut outdated = host::OutdatedPackages::empty();
    outdated.apt.insert("htop".into());
    app.store_outdated_override = Some(outdated);

    app.check_store_updates();
    wait_for_store_check(&mut app);

    let plan = app
        .store_pm_update_for("htop")
        .expect("htop PM güncellemesi");
    assert_eq!(plan.method, crate::store::InstallMethod::Apt);
    assert!(
        plan.argv.iter().any(|a| a == "--only-upgrade"),
        "{:?}",
        plan.argv
    );
    assert!(app.store_has_pending_update("htop"));
    assert!(
        app.status_message.contains("paket yöneticisi"),
        "mesaj: {}",
        app.status_message
    );
    let _ = std::fs::remove_file(&cache_path);
}

#[test]
fn store_popular_sort_puts_most_starred_first() {
    let mut app = sample_app();
    app.select_store_tab();
    let category = app.selected_store_category().to_string();
    let last_id = app
        .filtered_store_apps()
        .last()
        .map(|e| e.id.clone())
        .expect("kategoride uygulama olmalı");
    for e in app.store.entries_mut() {
        e.stars = None;
        e.installs = None;
        if e.id == last_id {
            e.stars = Some(99_000);
        }
    }
    app.handle_key(key(crossterm::event::KeyCode::Char('y')))
        .unwrap();
    assert!(app.store_sort_popular);
    assert_eq!(app.selected_store_category(), category);
    assert_eq!(app.filtered_store_apps()[0].id, last_id);
    app.handle_key(key(crossterm::event::KeyCode::Char('y')))
        .unwrap();
    assert_ne!(app.filtered_store_apps()[0].id, last_id);
}

#[test]
fn store_profile_confirm_skips_installed_apps() {
    let mut app = sample_app();
    app.select_store_tab();
    let profile = app
        .store
        .profiles()
        .iter()
        .find(|p| p.apps.len() >= 2)
        .cloned()
        .expect("gömülü takım olmalı");
    let index = app
        .store
        .profiles()
        .iter()
        .position(|p| p.id == profile.id)
        .unwrap();
    let done = profile.apps[0].clone();
    app.store_status
        .insert(done.clone(), crate::detection::InstalledStatus::Installed);

    app.handle_key(key(crossterm::event::KeyCode::Char('t')))
        .unwrap();
    assert!(matches!(
        app.modal,
        modal::Modal::StoreProfiles { index: 0 }
    ));
    for _ in 0..index {
        app.handle_key(key(crossterm::event::KeyCode::Down))
            .unwrap();
    }
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    match &app.modal {
        modal::Modal::Confirm {
            question,
            action: modal::ConfirmAction::InstallStoreProfile { name, apps },
        } => {
            assert_eq!(name, &profile.name);
            assert!(!apps.contains(&done), "kurulu araç yeniden kurulmamalı");
            assert!(question.contains("Zaten kurulu:"), "{question}");
        }
        other => panic!("takım onayı beklenirdi: {other:?}"),
    }
}

#[test]
fn store_install_queue_waits_for_open_windows() {
    let mut app = sample_app();
    app.store_queue
        .push_back(StoreQueueItem::Install("ripgrep".into()));
    app.modal = modal::Modal::StoreProfiles { index: 0 };
    app.advance_store_install_queue();
    assert_eq!(app.store_queue.len(), 1, "açık pencere bölünmemeli");
}

#[test]
fn update_center_lists_pending_updates_and_confirms_with_command() {
    let mut app = sample_app();
    quiet_pm_probe(&mut app);
    app.update_check_ran = true;
    app.store_status
        .insert("htop".into(), crate::detection::InstalledStatus::Installed);
    app.store_pm_updates.insert(
        "htop".into(),
        host::PmUpdatePlan {
            method: crate::store::InstallMethod::Apt,
            argv: vec![
                "sudo".into(),
                "apt".into(),
                "install".into(),
                "--only-upgrade".into(),
                "-y".into(),
                "htop".into(),
            ],
            hint: "htop".into(),
        },
    );
    let items = app.update_center_items();
    assert_eq!(items.len(), 1);
    assert!(items[0].via_pm && items[0].command.contains("--only-upgrade"));

    app.handle_key(key(crossterm::event::KeyCode::Char('v')))
        .unwrap();
    assert!(matches!(app.modal, modal::Modal::Updates { index: 0 }));
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    match &app.modal {
        modal::Modal::Confirm { question, action } => {
            assert!(
                question.contains("apt install --only-upgrade"),
                "{question}"
            );
            assert!(matches!(
                action,
                modal::ConfirmAction::UpdateStoreApp { id, .. } if id == "htop"
            ));
        }
        other => panic!("onay modalı beklenirdi: {other:?}"),
    }
}

#[test]
fn quick_access_lists_favorites_commands_and_recents() {
    use crate::app::hub::QuickItem;
    let mut app = sample_app();
    for e in app.catalog.entries_mut() {
        e.status = crate::detection::InstalledStatus::Installed;
    }
    let ids: Vec<String> = app.catalog.entries().iter().map(|e| e.id.clone()).collect();
    let (fav, recent) = (ids[0].clone(), ids[1].clone());
    for e in app.catalog.entries_mut() {
        e.favorite = e.id == fav;
    }
    app.state.file.command_favorites.insert("tar".into());
    app.state.file.recents.insert(
        0,
        crate::config::state::RecentEntry {
            id: recent.clone(),
            name: recent.clone(),
            at: now_secs(),
            status: crate::config::state::AttemptStatus::RequestSent,
        },
    );
    let items = app.quick_access_items();
    assert!(matches!(&items[0], QuickItem::FavoriteTool { id, .. } if *id == fav));
    assert!(items
        .iter()
        .any(|i| matches!(i, QuickItem::FavoriteCommand { id, .. } if id == "tar")));
    assert!(items
        .iter()
        .any(|i| matches!(i, QuickItem::Recent { id, .. } if *id == recent)));

    // Komut favorisine Enter → komut kartı.
    app.handle_key(key(crossterm::event::KeyCode::Char('r')))
        .unwrap();
    assert_eq!(app.modal, modal::Modal::History);
    let cmd_pos = app
        .quick_access_items()
        .iter()
        .position(|i| matches!(i, QuickItem::FavoriteCommand { .. }))
        .unwrap();
    for _ in 0..cmd_pos {
        app.handle_key(key(crossterm::event::KeyCode::Down))
            .unwrap();
    }
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    assert_eq!(app.tab, Tab::Commands);
    assert_eq!(
        app.selected_bank_command().map(|c| c.id.as_str()),
        Some("tar")
    );
}

#[test]
fn quick_access_launch_from_settings_leaves_no_picker_open() {
    fn ok_launcher(
        _e: &crate::catalog::CatalogEntry,
        _h: &std::path::Path,
        _o: &crate::launcher::LaunchOptions,
    ) -> Result<crate::launcher::LaunchOutcome, NovaError> {
        Ok(crate::launcher::LaunchOutcome {
            tool: "Test".into(),
            action: crate::launcher::LaunchAction::Program,
            terminal: "Konsole",
            working_directory: PathBuf::from("/home/kullanici"),
            emulator_pid: 7,
        })
    }
    let mut app = sample_app();
    for e in app.catalog.entries_mut() {
        e.status = crate::detection::InstalledStatus::Installed;
    }
    let fav = app.catalog.entries()[0].id.clone();
    for e in app.catalog.entries_mut() {
        e.favorite = e.id == fav;
    }
    app.set_launcher(ok_launcher);
    app.select_settings_tab();
    app.open_theme_picker();

    // `R` her sekmede çalışır: tema seçici açıkken favori aracı başlat.
    app.handle_key(key(crossterm::event::KeyCode::Char('r')))
        .unwrap();
    assert_eq!(app.modal, modal::Modal::History);
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();

    assert_eq!(app.tab, Tab::Tools);
    assert!(
        !app.settings_side_picker_open(),
        "Ayarlar'dan çıkınca seçici açık kalmamalı"
    );
    // Araçlarım'da Esc görünmeyen bir seçiciyi kapatmaya harcanmamalı:
    // odak bir adım geri (araç listesi → sekmeler) gider.
    assert_eq!(app.focus, PanelFocus::Tool);
    app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
    assert_eq!(app.focus, PanelFocus::Category, "{}", app.status_message);
}

#[test]
fn store_enter_confirms_pm_update_after_u() {
    let mut app = sample_app();
    quiet_pm_probe(&mut app);
    app.select_store_tab();
    // htop kategorisine git.
    if let Some(idx) = STORE_CATEGORIES.iter().position(|c| *c == "Sistem") {
        app.store_category_index = idx;
    }
    let apps = app.filtered_store_apps();
    let htop_pos = apps.iter().position(|e| e.id == "htop").expect("htop");
    app.store_app_index = htop_pos;
    app.store_pm_updates.insert(
        "htop".into(),
        host::PmUpdatePlan {
            method: crate::store::InstallMethod::Apt,
            argv: vec![
                "sudo".into(),
                "apt".into(),
                "install".into(),
                "--only-upgrade".into(),
                "-y".into(),
                "htop".into(),
            ],
            hint: "htop".into(),
        },
    );
    app.select_store_app();
    match &app.modal {
        modal::Modal::Confirm { question, action } => {
            assert!(
                question.contains("güncellensin") && question.contains("apt"),
                "{question}"
            );
            assert!(matches!(
                action,
                modal::ConfirmAction::UpdateStoreApp { id, .. } if id == "htop"
            ));
        }
        other => panic!("PM güncelleme onayı beklenirdi: {other:?}"),
    }
}

#[test]
fn host_aware_install_confirm_uses_available_pm() {
    // Katalog birincili brew olan crush; Linux + yalnızca cargo notes’ta
    // yok → brew kalır. gitui: apt birincil, notes’ta cargo var.
    // Bu test yalnızca resolve_install_plan birimini app confirm metninde
    // yansıtır: pipx-only host’ta aider pipx gösterir.
    let mut app = sample_app();
    app.store_status
        .insert("aider".into(), crate::detection::InstalledStatus::Missing);
    app.select_store_tab();
    if let Some(idx) = STORE_CATEGORIES.iter().position(|c| *c == "AI") {
        app.store_category_index = idx;
    }
    let apps = app.filtered_store_apps();
    let pos = apps.iter().position(|e| e.id == "aider").expect("aider");
    app.store_app_index = pos;
    app.select_store_app();
    match &app.modal {
        modal::Modal::Confirm { question, .. } => {
            assert!(
                question.contains("pipx") && question.contains("aider-chat"),
                "{question}"
            );
        }
        other => panic!("kurulum onayı beklenirdi: {other:?}"),
    }
}

#[test]
fn store_install_syncs_gemini_into_ai_catalog_category() {
    // gemini-cli mağazada AI’da; ana katalogda yok. Kurulum sonrası
    // "AI ve Kodlama" altında görünmeli ve başlatılabilir olmalı.
    let mut app = sample_app_with_category("AI ve Kodlama");
    assert!(
        app.catalog.get_by_id("gemini-cli").is_none(),
        "önkoşul: gemini-cli gömülü katalogda olmamalı"
    );
    let outcome = crate::store::install::InstallOutcome {
        app_id: "gemini-cli".into(),
        app_name: "Gemini CLI".into(),
        version: "0.0.0".into(),
        executable_path: PathBuf::from("/tmp/fake-gemini"),
        install_dir: PathBuf::from("/tmp"),
        summary: "test kurulum".into(),
    };
    app.apply_install_outcome(outcome);
    let entry = app
        .catalog
        .get_by_id("gemini-cli")
        .expect("kurulum sonrası katalogda olmalı");
    assert_eq!(entry.category, "AI ve Kodlama");
    assert_eq!(entry.executable, "gemini");
    assert!(
        app.state
            .file
            .custom_tools
            .iter()
            .any(|t| t.id == "gemini-cli"),
        "state.toml custom_tools’a yazılmalı"
    );
    // Kurulum sonrası PATH’te bulunursa ana listede görünür.
    if let Some(entry) = app
        .catalog
        .entries_mut()
        .iter_mut()
        .find(|e| e.id == "gemini-cli")
    {
        entry.status = InstalledStatus::Installed;
    }
    let tools = app.filtered_tools();
    assert!(
        tools.iter().any(|t| t.id == "gemini-cli"),
        "AI kategorisi filtresinde görünmeli"
    );
}

#[test]
fn store_sync_skips_when_catalog_already_has_matching_executable() {
    // opencode hem store hem catalog’da; ikinci ekleme olmamalı.
    let mut app = sample_app();
    let before = app.catalog.entries().len();
    app.store_status.insert(
        "opencode".into(),
        crate::detection::InstalledStatus::Installed,
    );
    app.sync_store_app_to_catalog("opencode");
    assert_eq!(app.catalog.entries().len(), before);
    assert!(!app
        .state
        .file
        .custom_tools
        .iter()
        .any(|t| t.id == "opencode"));
}

#[test]
fn kurulu_detail_description_follows_store_catalog_match() {
    use crate::store::sync::{detail_description_for_tool, find_store_for_catalog_tool};

    let app = sample_app();
    let btm = app
        .catalog
        .entries()
        .iter()
        .find(|e| e.id == "btm")
        .expect("btm katalogda olmalı");
    let store =
        find_store_for_catalog_tool(app.store.entries(), &btm.id, &btm.executable, &btm.args)
            .expect("btm → Mağaza bottom eşleşmeli");
    assert_eq!(store.id, "bottom");
    let desc = detail_description_for_tool(&btm.description, Some(store));
    assert_eq!(desc, store.description.as_str());
    assert_ne!(
        desc,
        btm.description.as_str(),
        "Kurulu, Mağaza açıklamasını kullanmalı (id/ikili eşleşmesi)"
    );

    let speed = app
        .catalog
        .entries()
        .iter()
        .find(|e| e.id == "cloudflare-speed-test")
        .expect("cloudflare-speed-test katalogda olmalı");
    assert!(
        find_store_for_catalog_tool(
            app.store.entries(),
            &speed.id,
            &speed.executable,
            &speed.args,
        )
        .is_none(),
        "özel argv’li hız testi curl Mağaza kaydına bağlanmamalı"
    );
    assert_eq!(
        detail_description_for_tool(&speed.description, None),
        speed.description.as_str()
    );
}

#[test]
fn kurulu_update_not_offered_for_exe_only_magaza_match() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    // btm → Mağaza bottom yalnızca ikili eşleşmesi; Update yok.
    let tools = app.filtered_tools();
    let i = tools
        .iter()
        .position(|e| e.id == "btm")
        .expect("btm kurulu listede olmalı");
    app.tool_index = i;
    app.store_host_tools_override = Some(host::HostTools::from_flags(true, true, true, true, true));
    assert!(
        app.selected_tool_update_offer().is_none(),
        "yalnızca ikili Mağaza eşleşmesi Kurulu Update vermemeli"
    );
}

#[test]
fn kurulu_update_confirm_shows_full_command_for_verified_pkg() {
    let mut app = sample_app();
    // Store entry’yi apt’ye zorla.
    let Some(htop_store) = app.store.entries_mut().iter_mut().find(|e| e.id == "htop") else {
        // Gömülü katalogda htop yoksa (şema değişti) atla.
        return;
    };
    htop_store.install_method = crate::store::InstallMethod::Apt;
    htop_store.install_command = Some(vec![
        "sudo".into(),
        "apt".into(),
        "install".into(),
        "-y".into(),
        "htop".into(),
    ]);
    let htop_store = app.store.get_by_id("htop").unwrap().clone();
    if app.catalog.get_by_id("htop").is_none() {
        let tool = crate::store::sync::tool_entry_from_store(&htop_store);
        let mut entry = crate::catalog::catalog_entry_from_tool(&tool).unwrap();
        // filtered_tools yalnızca Kurulu gösterir.
        entry.status = crate::detection::InstalledStatus::Installed;
        entry.resolved_path = Some(PathBuf::from("/usr/bin/htop"));
        app.catalog.entries_mut().push(entry);
    } else if let Some(e) = app
        .catalog
        .entries_mut()
        .iter_mut()
        .find(|e| e.id == "htop")
    {
        e.status = crate::detection::InstalledStatus::Installed;
        e.resolved_path = Some(PathBuf::from("/usr/bin/htop"));
    }
    app.store_host_tools_override = Some(host::HostTools::from_flags(
        true, false, false, false, false,
    ));
    let tools = app.filtered_tools();
    let i = tools
        .iter()
        .position(|e| e.id == "htop")
        .expect("htop kurulu listede olmalı");
    app.tool_index = i;
    let offer = app
        .selected_tool_update_offer()
        .expect("htop id eşleşmesi + apt → Update");
    assert!(offer.full_command().contains("htop"));
    app.confirm_selected_tool_update();
    match &app.modal {
        modal::Modal::Confirm { question, action } => {
            assert!(
                question.contains("Komut:"),
                "onay modalı tam komutu göstermeli: {question}"
            );
            assert!(matches!(
                action,
                modal::ConfirmAction::UpdateStoreApp { id, .. } if id == "htop"
            ));
        }
        other => panic!("beklenen Confirm modalı, geldi: {other:?}"),
    }
}

#[test]
fn kurulu_project_links_from_trusted_store_match() {
    let app = sample_app();
    let btm = app
        .catalog
        .entries()
        .iter()
        .find(|e| e.id == "btm")
        .expect("btm");
    let store = crate::store::sync::find_store_for_catalog_tool(
        app.store.entries(),
        &btm.id,
        &btm.executable,
        &btm.args,
    )
    .expect("bottom");
    let links = crate::store::sync::tool_project_links(None, None, Some(store));
    assert!(
        !links.is_empty(),
        "Mağaza source https ise proje bağlantısı olmalı"
    );
    assert!(links.iter().all(|l| l.url.starts_with("https://")));
}

#[test]
fn apply_install_outcome_is_idempotent_for_catalog_sync() {
    let mut app = sample_app();
    let outcome = crate::store::install::InstallOutcome {
        app_id: "qwen-code".into(),
        app_name: "Qwen Code".into(),
        version: String::new(),
        executable_path: PathBuf::from("/tmp/qwen"),
        install_dir: PathBuf::from("/tmp"),
        summary: "ok".into(),
    };
    app.apply_install_outcome(outcome.clone());
    app.apply_install_outcome(outcome);
    assert_eq!(
        app.catalog
            .entries()
            .iter()
            .filter(|e| e.id == "qwen-code")
            .count(),
        1
    );
}

#[test]
fn github_stars_use_verified_release_repo_only() {
    let mut app = sample_app();
    app.set_tab(Tab::Store);
    let git_idx = crate::store::STORE_CATEGORIES
        .iter()
        .position(|c| *c == "Git")
        .expect("Git");
    app.store_category_index = git_idx;
    let apps = app.filtered_store_apps();
    let i = apps
        .iter()
        .position(|e| e.id == "lazygit")
        .expect("lazygit");
    app.store_app_index = i;
    let repo = app
        .visible_detail_github_repo()
        .expect("lazygit verified repo");
    assert_eq!(repo.key(), "jesseduffield/lazygit");

    // source GitHub olsa bile repository_url/release yoksa yıldız yok.
    if let Some(entry) = app
        .store
        .entries_mut()
        .iter_mut()
        .find(|e| e.id == "lazygit")
    {
        entry.release = None;
        entry.repository_url = None;
        entry.source = "https://github.com/jesseduffield/lazygit".into();
    }
    assert!(
        app.visible_detail_github_repo().is_none(),
        "yalnızca source yıldız için yetmemeli"
    );
    if let Some(entry) = app
        .store
        .entries_mut()
        .iter_mut()
        .find(|e| e.id == "lazygit")
    {
        entry.repository_url = Some("https://github.com/jesseduffield/lazygit".into());
    }
    assert_eq!(
        app.visible_detail_github_repo().map(|r| r.key()).as_deref(),
        Some("jesseduffield/lazygit")
    );
}

/// Mağaza'da lazygit seçili örnek uygulama; yıldız sorgusu ağa çıkmaz.
fn app_on_lazygit(fetcher: crate::store::stars::StarsFetchFn) -> App {
    let mut app = sample_app();
    app.set_tab(Tab::Store);
    let git_idx = crate::store::STORE_CATEGORIES
        .iter()
        .position(|c| *c == "Git")
        .expect("Git");
    app.store_category_index = git_idx;
    let apps = app.filtered_store_apps();
    let i = apps
        .iter()
        .position(|e| e.id == "lazygit")
        .expect("lazygit");
    app.store_app_index = i;
    app.github_stars_fetcher = fetcher;
    app
}

/// Bu teste özel, henüz var olmayan yıldız önbelleği dosyası.
fn test_stars_path(tag: &str) -> PathBuf {
    let path = crate::store::test_store_dir().join(format!("stars-cache-{tag}.toml"));
    let _ = std::fs::remove_file(&path);
    path
}

fn wait_for_stars(app: &mut App) {
    for _ in 0..400 {
        app.poll_github_stars();
        if app.github_stars_job.is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("yıldız sorgusu bitmedi");
}

const LAZYGIT: &str = "jesseduffield/lazygit";

#[test]
fn github_stars_session_cache_skips_repeat_fetch() {
    let mut app = app_on_lazygit(|_, _| panic!("taze sayı varken ağa çıkılmamalı"));
    app.github_stars_cache
        .insert(LAZYGIT, 12345, crate::store::manifest::now_secs());
    app.ensure_github_stars_for_visible_detail();
    assert!(
        app.github_stars_job.is_none(),
        "önbellekte varken ağ işi başlamamalı"
    );
    let shown = crate::store::stars::stars_display_line(&app.github_stars_cache, LAZYGIT);
    assert_eq!(shown, "Yıldız: 12345");
    assert!(!shown.to_lowercase().contains("token"));
}

#[test]
fn github_stars_from_an_earlier_run_need_no_request() {
    let path = test_stars_path("onceki");
    let mut first = app_on_lazygit(|_, _| Ok(84_392));
    first.github_stars_cache = crate::store::stars::StarsCache::load(path.clone());
    first.ensure_github_stars_for_visible_detail();
    wait_for_stars(&mut first);

    // Yeni açılış: sayı diskten gelir, istek yok.
    let mut next = app_on_lazygit(|_, _| panic!("taze sayı diskte varken ağa çıkılmamalı"));
    next.github_stars_cache = crate::store::stars::StarsCache::load(path.clone());
    next.ensure_github_stars_for_visible_detail();
    assert!(next.github_stars_job.is_none());
    assert_eq!(next.github_stars_cache.stars(LAZYGIT), Some(84_392));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn github_stars_refresh_an_old_count_once_and_save_it() {
    let path = test_stars_path("bayat");
    let mut app = app_on_lazygit(|_, _| Ok(90_000));
    app.github_stars_cache = crate::store::stars::StarsCache::load(path.clone());
    app.github_stars_cache.insert(LAZYGIT, 100, 0);
    app.ensure_github_stars_for_visible_detail();
    assert!(
        app.github_stars_job.is_some(),
        "süresi geçmiş sayı yenilenir"
    );
    // Yenilenirken eski sayı ekranda kalır.
    assert_eq!(
        crate::store::stars::stars_display_line(&app.github_stars_cache, LAZYGIT),
        "Yıldız: 100"
    );
    wait_for_stars(&mut app);
    assert_eq!(app.github_stars_cache.stars(LAZYGIT), Some(90_000));
    assert_eq!(
        crate::store::stars::StarsCache::load(path.clone()).stars(LAZYGIT),
        Some(90_000),
        "yeni sayı diske yazılır"
    );
    // Aynı oturumda yeniden sorulmaz.
    app.ensure_github_stars_for_visible_detail();
    assert!(app.github_stars_job.is_none());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn github_stars_ask_one_repository_at_a_time() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn slow_fetch(_: &str, _: &str) -> Result<u64, String> {
        CALLS.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(100));
        Ok(1)
    }
    let mut app = app_on_lazygit(slow_fetch);
    // Ana döngü her turda sorar; sorgu sürerken yenisi başlamamalı.
    for _ in 0..3 {
        app.ensure_github_stars_for_visible_detail();
    }
    wait_for_stars(&mut app);
    app.ensure_github_stars_for_visible_detail();
    assert!(app.github_stars_job.is_none());
    assert_eq!(CALLS.load(Ordering::SeqCst), 1, "tek istek");
}

#[test]
fn github_stars_failed_refresh_keeps_the_old_count() {
    let mut app = app_on_lazygit(|_, _| Err("GitHub API hız sınırına ulaşıldı".into()));
    app.github_stars_cache.insert(LAZYGIT, 100, 0);
    app.ensure_github_stars_for_visible_detail();
    assert!(
        app.github_stars_job.is_some(),
        "süresi geçmiş sayı yenilenir"
    );
    wait_for_stars(&mut app);
    assert_eq!(
        crate::store::stars::stars_display_line(&app.github_stars_cache, LAZYGIT),
        "Yıldız: 100",
        "hız sınırı eski sayıyı silmez"
    );
    app.ensure_github_stars_for_visible_detail();
    assert!(
        app.github_stars_job.is_none(),
        "bu oturumda yeniden denenmez"
    );
}
