//! Mağaza sekmesinin yerleşimini doğrulayan çizim (render) testleri.
//!
//! Mağaza, ayrı bir modal değil; ana ekranın sekme listesindeki son satırdır.
//! Yeterince geniş terminallerde ekran **dört sütuna** döner: sekme listesi,
//! mağaza kategorileri, uygulamalar ve sağ detay. Bu testler `TestBackend`
//! ile çizilmiş arabelleği okur; gerçek bir terminal açılmaz.

use nova::app::{App, Tab};
use nova::catalog::Catalog;
use ratatui::{backend::TestBackend, Terminal};

/// Uygulamayı oluşturur (gömülü katalog + gömülü mağaza).
fn app() -> App {
    let entries = nova::catalog::loader::builtin_catalog().expect("gömülü katalog okunmalı");
    App::new(Catalog::from_entries(entries).expect("katalog oluşturulamadı"))
}

/// Ekranı satırlara çevirir.
fn render(app: &App, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| nova::ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

/// Tüm satırların birleşimidir; arama için kullanılır.
fn all_text(lines: &[String]) -> String {
    lines.join("\n")
}

#[test]
fn store_tab_renders_three_panels() {
    let mut app = app();
    app.select_store_tab();
    let lines = render(&app, 150, 42);
    let text = all_text(&lines);

    assert!(text.contains("Kategoriler"), "sekme listesi yok");
    assert!(
        text.contains("Mağaza Kategorileri"),
        "mağaza kategorileri yok"
    );
    assert!(text.contains("Mağaza Detay"), "mağaza detayı yok");
    // Uygulama listesi başlığı seçili kategoriye göre değişir.
    assert!(text.contains("AI ("), "uygulama listesi başlığı yok");
    // Geniş düzende detay sağ paneldedir (Borders::ALL başlığı).
    assert!(
        text.lines()
            .any(|l| l.contains("Mağaza Detay") && l.contains('─')),
        "sağ detay paneli kenarlıklı olmalı"
    );
}

#[test]
fn store_tab_is_above_settings_in_the_category_panel() {
    let mut app = app();
    app.select_store_tab();
    let lines = render(&app, 150, 42);
    let text = all_text(&lines);

    assert!(text.contains("Mağaza ("), "sol panelde Mağaza yok");
    assert!(text.contains("Ayarlar"), "sol panelde Ayarlar yok");
    app.select_settings_tab();
    let lines = render(&app, 150, 42);
    let text = all_text(&lines);
    assert!(
        text.contains("[Nova güncelle]") || text.contains("Nova güncelle"),
        "Ayarlar Nova güncelle düğmesi yok:\n{text}"
    );
    assert!(
        text.contains("[Mağaza kataloğu]") || text.contains("Mağaza kataloğu"),
        "Ayarlar Mağaza kataloğu düğmesi yok"
    );
    assert!(
        text.contains("[Özel araç ekle]") || text.contains("Özel araç"),
        "Ayarlar özel araç düğmesi yok"
    );
    assert!(text.contains("[Tema]"), "Ayarlar Tema düğmesi yok");
}

#[test]
fn selecting_a_store_category_changes_the_app_list() {
    let mut app = app();
    app.select_store_tab();
    // "Dosya ve Arama" mağaza kategorisine geç.
    let target = nova::store::STORE_CATEGORIES
        .iter()
        .position(|c| *c == "Dosya ve Arama")
        .expect("kategori var");
    app.store_category_index = target;

    // Kategori büyüdükçe liste kayar; tüm satırların görünmesi için uzun ekran.
    let lines = render(&app, 150, 120);
    let text = all_text(&lines);
    assert!(text.contains("ripgrep"), "ripgrep listede değil");
    assert!(text.contains("fzf"), "fzf listede değil");
    assert!(text.contains("eza"), "eza listede değil");
}

#[test]
fn leaving_the_store_tab_restores_the_tool_layout() {
    let mut app = app();
    app.select_store_tab();
    assert_eq!(app.tab, Tab::Store);

    // Sekme listesine dön ve yukarı hareketle mağazadan çık.
    app.set_tab_index(0);
    assert_ne!(app.tab, Tab::Store);

    let lines = render(&app, 150, 42);
    let text = all_text(&lines);
    assert!(text.contains("Kategoriler"), "sekme listesi yok");
    assert!(
        !text.contains("Mağaza Kategorileri"),
        "mağaza paneli kapanmalıydı"
    );
    assert!(!text.contains("Mağaza Detay"), "mağaza detayı kapanmalıydı");
}

#[test]
fn store_tab_narrow_layout_stacks_categories_over_apps() {
    let mut app = app();
    app.select_store_tab();
    app.narrow_mode = true;
    let lines = render(&app, 60, 30);
    let text = all_text(&lines);
    assert!(text.contains("Mağaza Kategorileri"), "kategori paneli yok");
    assert!(text.contains("Mağaza Detay"), "mağaza detayı yok");
    // Uygulama listesi başlığı da görünmeli.
    assert!(text.contains("AI ("), "uygulama listesi başlığı yok");
}

#[test]
fn store_detail_shows_trust_badge() {
    let mut app = app();
    app.select_store_tab();
    // AI kategorisindeki ilk kayıtlar pipx/npm → trust class C.
    let lines = render(&app, 150, 42);
    let text = all_text(&lines);
    assert!(text.contains("Güven:"), "detayda Güven satırı yok");
    assert!(
        text.contains("Güven: C")
            || text.contains("Güven: D")
            || text.contains("Güven: A")
            || text.contains("Güven: B"),
        "A/B/C/D güven sınıfı detayda görünmeli: {text}"
    );
    // Liste satırında eski [manual]/[hash] rozeti olmamalı.
    assert!(
        !text.contains("[manual]") && !text.contains("[hash]") && !text.contains("[hash+sig]"),
        "liste rozetleri kaldırılmış olmalı"
    );

    // Dosya ve Arama: ripgrep (download_archive, imzasız) → D + hash.
    // Katalog sırası değişebilir; id ile seç.
    let target = nova::store::STORE_CATEGORIES
        .iter()
        .position(|c| *c == "Dosya ve Arama")
        .expect("kategori var");
    app.store_category_index = target;
    let apps = app.filtered_store_apps();
    let pos = apps
        .iter()
        .position(|e| e.id == "ripgrep")
        .expect("ripgrep Dosya ve Arama’da olmalı");
    app.store_app_index = pos;
    let lines = render(&app, 150, 42);
    let text = all_text(&lines);
    assert!(!text.contains("[hash]"), "liste satırında [hash] olmamalı");
    assert!(text.contains("Güven:"), "detayda Güven satırı yok");
    assert!(
        text.contains("Güven: D") || text.contains("Güven: B") || text.contains("(hash"),
        "arşiv güven sınıfı/bütünlük detayda görünmeli"
    );
}

#[test]
fn installed_tools_wide_layout_puts_detail_on_the_side_like_store() {
    let app = app();
    let lines = render(&app, 120, 36);
    let text = all_text(&lines);
    assert!(text.contains("Detay"), "kurulu detay yok:\n{text}");
    // Yan panel Borders::ALL: başlık satırında yatay çizgi.
    assert!(
        text.lines().any(|l| l.contains("Detay") && l.contains('─')),
        "kurulu yan detay kenarlıklı olmalı (Mağaza gibi):\n{text}"
    );
    assert!(
        nova::ui::tool_detail_side_layout(true, 120, nova::ui::SECONDARY_PANEL_WIDTH_DEFAULT,),
        "120 sütunda yan detay açılmalı"
    );
}

#[test]
fn job_progress_modal_renders_phase_bar_and_log_inside_nova() {
    let mut app = app();
    app.modal = nova::app::modal::Modal::JobProgress {
        kind: nova::progress::JobKind::NovaRepo,
        title: "Nova kaynak güncellemesi".into(),
        command: "cargo install --git … --force --locked".into(),
        phase: "Derleniyor".into(),
        status_line: "Derleniyor: nova".into(),
        log: vec![
            "$ cargo install --git …".into(),
            "   Compiling nova v0.1.0".into(),
        ],
        log_scroll: 0,
        spinner: 3,
        done: None,
    };
    let lines = render(&app, 100, 30);
    let text = all_text(&lines);
    assert!(text.contains("İlerleme"), "ilerleme modalı yok:\n{text}");
    assert!(text.contains("Derleniyor"), "faz yok:\n{text}");
    assert!(text.contains("Compiling nova"), "günlük yok:\n{text}");
    assert!(
        text.contains('█') || text.contains('░'),
        "ilerleme çubuğu yok:\n{text}"
    );
}

/// AI kategorisinde verilen kimlikli uygulamayı seçer.
fn select_store_app(app: &mut App, id: &str) {
    app.select_store_tab();
    let apps = app.filtered_store_apps();
    let pos = apps
        .iter()
        .position(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} AI kategorisinde olmalı"));
    app.store_app_index = pos;
}

#[test]
fn store_card_shows_extra_commands_from_catalog() {
    let mut app = app();
    select_store_app(&mut app, "claude");
    let (_, actions) = app
        .store_extra_actions()
        .expect("Claude Code için katalog eylemleri olmalı");
    assert!(
        actions.iter().any(|a| a.args == ["--resume"]),
        "devam et (--resume) eylemi olmalı"
    );
    let text = all_text(&render(&app, 150, 42));
    assert!(
        text.contains("EKSTRA KOMUTLAR"),
        "ekstra komutlar bölümü yok"
    );
    assert!(text.contains("claude --resume"), "devam komutu kartta yok");
}

#[test]
fn store_card_details_toggle_with_i() {
    let mut app = app();
    select_store_app(&mut app, "claude");
    let collapsed = all_text(&render(&app, 150, 42));
    assert!(
        !collapsed.contains("Program: "),
        "ayrıntılar kapalı başlamalı"
    );
    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('i'),
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    assert!(app.store_details_expanded);
    let expanded = all_text(&render(&app, 150, 42));
    assert!(
        expanded.contains("Program: "),
        "ayrıntılar açılınca teknik satırlar görünmeli"
    );
}

#[test]
fn store_d_opens_try_confirmation_or_explains() {
    use nova::app::modal::{ConfirmAction, Modal};
    let mut app = app();
    select_store_app(&mut app, "amp");
    app.handle_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('d'),
        crossterm::event::KeyModifiers::empty(),
    ))
    .unwrap();
    match (&app.modal, app.store_try_argv()) {
        (
            Modal::Confirm {
                action: ConfirmAction::TryStoreApp { argv, .. },
                question,
            },
            Some(expected),
        ) => {
            assert_eq!(argv, &expected);
            assert!(
                question.contains("@sourcegraph/amp"),
                "onay paketi göstermeli"
            );
        }
        (Modal::None, None) => {
            assert!(app.status_message.contains("kurmadan denenemiyor"));
        }
        other => panic!("beklenmeyen durum: {other:?}"),
    }
}
