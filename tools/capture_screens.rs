//! Nova TUI ekran görüntüsü yakalayıcı (docs/screenshots).
//!
//! Gerçek bir PTY açmaz: `ratatui::backend::TestBackend` ile `ui::draw`
//! çıktısını hücre hücre JSON’a döker. PNG üretimi için
//! `docs/screenshots/render_frames.py` kullanılır.
//!
//! Kullanım:
//!   cargo run --bin capture-screens -- docs/screenshots/frames
//!   python3 docs/screenshots/render_frames.py docs/screenshots/frames docs/screenshots

use crossterm::event::KeyCode;
use nova::app::pages::{Action, PageId};
use nova::app::{App, PanelFocus};
use nova::catalog::{Catalog, CATEGORIES};
use nova::commands::CommandsBrowseMode;
use nova::detection::InstalledStatus;
use nova::machine::{Machine, Meter, Readings, Role, System};
use nova::settings::seen::{
    Clock, Daemon, Hardened, Person, Release, Shell, Ssh, Updates, Wall, Wrote, Zram,
};
use nova::settings::Seen;
use nova::startup::{Starter, Startup, State, Switch};
use nova::store::way::InstallHost;
use nova::store::CpuArch;
use ratatui::backend::TestBackend;
use ratatui::style::Color;
use ratatui::Terminal;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn main() {
    let out = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("docs/screenshots/frames"));
    fs::create_dir_all(&out).expect("frames dizini oluşturulamadı");

    capture_pages(&out);
    // Buradan sonrası eski görünüm.
    capture_main_list(&out);
    capture_store(&out);
    capture_settings(&out);
    capture_ai_actions(&out);
    capture_commands_start(&out);
    capture_commands_task_detail(&out);
    capture_commands_security_checklist(&out);
    capture_topic_guide_wide(&out);
    capture_topic_guide_learning(&out);
    capture_topic_guide_table_polish(&out);
    capture_topic_guide_table_rows(&out);
    capture_syntax_list(&out);
    capture_syntax_detail(&out);
    capture_quick_reference(&out);
    capture_quick_reference_card(&out);
    capture_onboarding(&out);
    capture_command_card(&out);
    capture_intent_search(&out);
    capture_windows_section(&out);
    capture_practice(&out);
    capture_cheat_sheet(&out);

    eprintln!("frames → {}", out.display());
}

/// Debian sunucuda yeni görünümle açılmış Nova.
fn page_app() -> App {
    let mut app = base_app();
    let installed = [
        "btop", "lazygit", "bat", "fzf", "rg", "duf", "gh", "yazi", "claude", "htop", "tmux",
        "ncdu", "curl", "vim", "git",
    ];
    // Çekimin yapıldığı makinede kurulu olanlar görüntüyü değiştirmesin.
    let status = |id: &str| match installed.contains(&id) {
        true => InstalledStatus::Installed,
        false => InstalledStatus::Missing,
    };
    for entry in app.catalog.entries_mut() {
        entry.status = status(&entry.id);
    }
    for (id, state) in app.store_status.iter_mut() {
        *state = status(id);
    }
    app.machine = Machine {
        system: System::Debian,
        name: "Debian 13".into(),
        role: Role::Server,
    };
    const GB: u64 = 1 << 30;
    app.meter = Meter::showing(Readings {
        cpu: Some(3),
        memory: Some((GB * 6 / 10, GB * 4)),
        disk: Some((GB * 8, GB * 80)),
    });
    app.show_pages();
    app.install_host = InstallHost {
        arch: Some(CpuArch::X86_64),
        ..InstallHost::elsewhere(System::Debian)
    };
    app.saw(new_server());
    app
}

/// Yeni kiralanmış, yarısı kurulmuş bir sunucuda görülenler.
fn new_server() -> Seen {
    Seen {
        whole: true,
        systemd: true,
        me: "ayse".into(),
        user: Some("ayse".into()),
        people: vec![Person {
            name: "ayse".into(),
            home: "/home/ayse".into(),
            admin: true,
            keys: Some(1),
            no_password: false,
        }],
        can_sudo: true,
        present: ["sudo", "sshd", "/run/sshd", "ping"]
            .map(String::from)
            .into(),
        updates: Some(Updates {
            all: 14,
            security: 3,
        }),
        ssh: Ssh {
            installed: true,
            active: true,
            ports: vec![22],
            password: Some(true),
        },
        wall: Some(Wall::Off),
        auto_update: Some(false),
        fail2ban: Some(Daemon::Missing),
        hardened: Some(Hardened::No),
        zram: Some(Zram::Off),
        release: Some(Release {
            now: "Debian 13".into(),
            ..Release::default()
        }),
        shells: vec![Shell {
            file: "/home/ayse/.bashrc".into(),
            lines: nova::content::settings().shell("bash"),
            wrote: Wrote::Nothing,
        }],
        zone: Some("Europe/Istanbul".into()),
        name: Some("evsunucu".into()),
        clock: Some(Clock::Synced),
        failed: Some(Vec::new()),
        disk: Some(10),
        ..Seen::default()
    }
}

/// Temizlenecek yeri olan bir masaüstü.
fn full_computer() -> Seen {
    const MB: u64 = 1_000_000;
    let mut seen = new_server();
    seen.present.extend(["flatpak", "docker"].map(String::from));
    seen.unused = Some(vec!["libeski".into()]);
    // Arch'ta sürüm yoktur.
    seen.release = None;
    seen.sizes = [
        ("package-cache", 3200 * MB),
        ("flatpak-unused", 2600 * MB),
        ("old-logs", 0),
        ("unused-packages", 410 * MB),
        ("thumbnails", 290 * MB),
        ("trash", 2100 * MB),
        ("docker-unused", 1400 * MB),
    ]
    .into();
    seen
}

/// Bir sunucuda açılışta başlayanlar.
fn services() -> Startup {
    let services = [
        ("nginx", true, State::Running),
        ("docker", true, State::Running),
        ("postgresql", true, State::Running),
        ("fail2ban", true, State::Failed),
        ("apache2", false, State::Stopped),
    ];
    let starter = |(name, on, state)| {
        let unit = format!("{name}.service");
        let about = nova::content::startup().service(name);
        Starter {
            id: format!("service:{name}"),
            name: String::from(name),
            on,
            state: Some(state),
            about: about.map_or("", |text| text.pick("tr")).into(),
            switch: Switch::Units {
                on: vec![unit.clone()],
                off: vec![unit],
            },
        }
    };
    let parts = "chrony cron getty networking rsyslog ssh ufw";
    Startup {
        services: services.map(starter).into(),
        parts: parts.split(' ').map(String::from).collect(),
        ..Startup::default()
    }
}

/// Yeni görünüm: açılan sayfalar, seçili satır ve görüntünün yüksekliği.
fn capture_pages(out: &Path) {
    for (page, row, height, name) in [
        (None, "Sunucumu kur ve koru", 24, "home"),
        (Some(PageId::Apps), "btop", 30, "my-apps"),
        (Some(PageId::Store), "Sistem", 34, "store"),
        (Some(PageId::App("lazydocker".into())), "Kur", 22, "app"),
        (
            Some(PageId::Command("tar".into())),
            "Arşivi aç",
            28,
            "command",
        ),
        (
            Some(PageId::Settings),
            "Nova ne değiştirdi?",
            31,
            "settings",
        ),
        (Some(PageId::Setup), "Sistemi güncelle", 27, "setup"),
        (
            Some(PageId::Setting("firewall".into())),
            "Uygula",
            28,
            "setting",
        ),
        (
            Some(PageId::Repairs),
            "Makine neden kapandı?",
            19,
            "repairs",
        ),
    ] {
        let mut app = page_app();
        if let Some(page) = page {
            app.run_action(Action::Open(page));
        }
        select(&mut app, row);
        dump(&mut app, 100, height, out.join(format!("page-{name}.json")));
    }
    let mut app = page_app();
    app.machine.role = Role::Desktop;
    app.run_action(Action::Open(PageId::Desktop));
    select(&mut app, "Belge ve not");
    dump(&mut app, 100, 24, out.join("page-desktop.json"));
    let mut app = page_app();
    app.machine.role = Role::Desktop;
    app.saw(full_computer());
    app.run_action(Action::Open(PageId::SettingKind("space".into())));
    dump(&mut app, 100, 28, out.join("page-space.json"));
    // Geniş pencere: liste, içi ve açıklaması yan yana.
    let mut app = page_app();
    app.machine.system = System::Arch;
    app.machine.name = "CachyOS".into();
    app.machine.role = Role::Desktop;
    app.saw(full_computer());
    app.run_action(Action::Open(PageId::Settings));
    select(&mut app, "Yer aç");
    dump(&mut app, 180, 26, out.join("page-wide.json"));
    let mut app = page_app();
    app.saw_startup(services());
    app.run_action(Action::Open(PageId::Startup));
    select(&mut app, "docker");
    dump(&mut app, 100, 26, out.join("page-startup.json"));
    let mut app = page_app();
    for letter in "hangi klasör yer kaplıyor".chars() {
        key(&mut app, KeyCode::Char(letter));
    }
    dump(&mut app, 100, 20, out.join("page-search.json"));
    capture_other_systems(out);
}

/// Windows, macOS ve Android'in "Hazırla" listeleri, kendi makinelerinde.
fn capture_other_systems(out: &Path) {
    for (system, name, row, done) in [
        (
            System::Windows,
            "Windows 11",
            "Güvenlik duvarını aç",
            "remote-login",
        ),
        (
            System::MacOs,
            "macOS 26",
            "Uygulamaları güncelle",
            "homebrew",
        ),
        (
            System::Android,
            "Termux",
            "Telefonunun dosyalarına eriş",
            "ssh-client",
        ),
    ] {
        let mut app = page_app();
        app.machine = Machine {
            system,
            name: name.into(),
            role: Role::Desktop,
        };
        app.install_host = InstallHost::elsewhere(system);
        let ids = [
            "homebrew",
            "system-firewall",
            "file-extensions",
            "hidden-files",
            "phone-files",
            "ssh-client",
        ];
        app.saw(Seen {
            whole: true,
            me: "ayse".into(),
            user: Some("ayse".into()),
            can_sudo: true,
            present: ["winget", "brew", "pkg"].map(String::from).into(),
            switches: ids.map(|id| (id, id == done)).into(),
            apps: Some(9),
            ..Seen::default()
        });
        app.run_action(Action::Open(PageId::Setup));
        select(&mut app, row);
        let name = format!("page-{}.json", system.id());
        dump(&mut app, 100, 18, out.join(name));
    }
}

/// Adı bu olan satıra iner.
fn select(app: &mut App, title: &str) {
    let page = app.page();
    let at = page.rows().iter().position(|row| row.title == title);
    let at = at.unwrap_or_else(|| panic!("satır yok: {title}"));
    (0..at).for_each(|_| key(app, KeyCode::Down));
}

fn base_app() -> App {
    // Ekran görüntüleri **gömülü (vendored) komut bankasından** üretilir:
    // kullanıcının disk önbelleği sürüme göre değişirse kareler kaymasın.
    let cache_dir = std::env::temp_dir().join("nova-capture-commands");
    std::env::set_var("NOVA_COMMANDS_DIR", &cache_dir);
    let entries = nova::catalog::loader::builtin_catalog().expect("gömülü katalog");
    let catalog = Catalog::from_entries(entries).expect("katalog");
    let mut app = App::new(catalog);
    // README görsellerinde dolu ana liste için gerçekçi kurulu set.
    mark_installed(
        &mut app,
        &[
            "btop",
            "fastfetch",
            "procs",
            "btm",
            "dust",
            "duf",
            "lazygit",
            "rg",
            "fd",
            "fzf",
            "eza",
            "bat",
            "yazi",
            "claude",
            "opencode",
            "codex",
            "minimax-code",
            "spf",
            "gdu",
            "bandwhich",
            "curl",
            "jq",
            "gh",
            "delta",
            "lazydocker",
        ],
    );
    // Mağaza durumunu da kısmen işaretle (liste rozetleri).
    for id in ["ripgrep", "fzf", "btop", "lazygit", "aider", "eza", "bat"] {
        app.store_status
            .insert(id.into(), InstalledStatus::Installed);
    }
    app
}

fn mark_installed(app: &mut App, ids: &[&str]) {
    for entry in app.catalog.entries_mut() {
        if ids.iter().any(|id| entry.id == *id) {
            entry.status = InstalledStatus::Installed;
            entry.resolved_path = Some(PathBuf::from(format!("/usr/bin/{}", entry.executable)));
        }
    }
}

fn set_category(app: &mut App, name: &str) {
    app.category_index = CATEGORIES
        .iter()
        .position(|c| *c == name)
        .unwrap_or_else(|| panic!("kategori yok: {name}"));
}

fn capture_main_list(out: &Path) {
    let mut app = base_app();
    set_category(&mut app, "Sistem ve Kaynak Kullanımı");
    app.focus = PanelFocus::Tool;
    app.tool_index = 0;
    app.status_message = "Nova — kurulu araçları başlat, Mağaza’dan yenilerini keşfet.".into();
    dump(&mut app, 120, 36, out.join("01-main-list.json"));
}

fn capture_store(out: &Path) {
    let mut app = base_app();
    app.select_store_tab();
    // Dosya ve Arama — ripgrep / fzf görünür.
    if let Some(idx) = nova::store::STORE_CATEGORIES
        .iter()
        .position(|c| *c == "Dosya ve Arama")
    {
        app.store_category_index = idx;
    }
    app.focus = PanelFocus::StoreApp;
    app.store_app_index = 0;
    app.status_message =
        "Mağaza: imzalı katalog + Nova-Store repo (main). Arch’ta pacman tercih edilir.".into();
    dump(&mut app, 140, 40, out.join("02-store.json"));
}

fn capture_settings(out: &Path) {
    let mut app = base_app();
    app.select_settings_tab();
    app.settings_action_index = 0; // Güncelle (Nova)
    app.focus = PanelFocus::Tool; // Ayarlar listesi vurgulu
    app.status_message =
        "Ayarlar: Güncelle · Mağaza kataloğu · Komut bankası · Tema · Dil · Gelişmiş.".into();
    // Ayarlar alt detay şeridini sade tutmak için AI kategorisinden çık.
    set_category(&mut app, "Sistem ve Kaynak Kullanımı");
    dump(&mut app, 100, 32, out.join("03-settings.json"));
}

fn capture_ai_actions(out: &Path) {
    let mut app = base_app();
    set_category(&mut app, "AI ve Kodlama");
    // Claude Code seçili; Enter → Mağaza tarzı aksiyon modalı.
    if let Some(idx) = app
        .filtered_tools()
        .iter()
        .position(|e| e.id == "claude")
        .or_else(|| app.filtered_tools().iter().position(|e| e.has_actions()))
    {
        app.tool_index = idx;
    }
    if let Some(entry) = app.selected_tool().cloned() {
        app.open_tool_actions_menu(&entry);
    }
    app.status_message = "Kurulu AI: Enter → aksiyon modalı (Aç / Devam / …). Esc kapatır.".into();
    dump(&mut app, 140, 36, out.join("04-ai-actions.json"));
}

/// Komut Rehberi · Başlangıç — Mod + Liste + yan Detay (max 3; TR tema).
fn capture_commands_start(out: &Path) {
    let mut app = base_app();
    app.select_commands_tab();
    assert_eq!(app.commands_mode, CommandsBrowseMode::Start);
    app.focus = PanelFocus::CommandsList;
    app.commands_entry_index = 0;
    app.status_message =
        "Komut Rehberi · Başlangıç: öğrenme sırası. PATH ≠ katalog. Çalıştırma yok.".into();
    // Yan detay için ≥140 sütun (tabs+mode+list_min+detail).
    dump(&mut app, 160, 40, out.join("05-commands-start.json"));
}

/// Komut Rehberi · Göreve göre drill + yan detay (commit sonrası: Grup+Liste+Detay).
///
/// Eski 4 sütunlu (Mod+Grup+Liste+Detay) düzeni bilinçli olarak yakalanmaz —
/// #62 yoğunluk kuralı: en fazla 3 içerik paneli.
fn capture_commands_task_detail(out: &Path) {
    let mut app = base_app();
    app.select_commands_tab();
    app.set_commands_mode(CommandsBrowseMode::ByTask);

    // disks / Disk alanını kontrol et — net görev + ilgili komutlar.
    let cats = app.commands_bank.task_categories();
    if let Some(idx) = cats.iter().position(|c| *c == "disks") {
        app.commands_category_index = idx;
    }
    let task_idx = app
        .filtered_tasks()
        .iter()
        .position(|t| t.id == "check-disk-space")
        .unwrap_or(0);
    app.commands_entry_index = task_idx;
    app.focus = PanelFocus::CommandsList;
    // Enter ile aynı yol: drill + commit (breadcrumb; mod paneli gizlenir).
    app.commands_task_drill = Some("check-disk-space".into());
    app.commands_entry_index = 0;
    app.commit_commands_guide();
    // Örnekli bir komut satırı seç (detay dolu görünsün).
    if let Some(idx) = app
        .filtered_bank_commands()
        .iter()
        .position(|c| !c.examples.is_empty())
    {
        app.commands_entry_index = idx;
    }
    app.status_message =
        "Göreve göre › Disk › Disk alanını kontrol et — ilgili komutlar; Enter çalıştırmaz.".into();
    dump(&mut app, 160, 42, out.join("06-commands-task-detail.json"));
}

/// Komut Rehberi · Sunucu güvenlik kontrolü (checklist; çalıştırmaz).
fn capture_commands_security_checklist(out: &Path) {
    let mut app = base_app();
    app.select_commands_tab();
    app.set_commands_mode(CommandsBrowseMode::ServerSecurity);
    app.focus = PanelFocus::CommandsList;
    app.commands_entry_index = 0;
    if let Some(step) = app.filtered_checklist_steps().first() {
        app.state
            .file
            .command_checklist
            .insert(step.state_key(), "ok".into());
    }
    app.status_message =
        "Sunucu güvenlik kontrolü — Space durum; tarama/çalıştırma yok; parola saklanmaz.".into();
    dump(
        &mut app,
        160,
        42,
        out.join("07-commands-security-checklist.json"),
    );
}

/// Terminal temelleri — geniş yan detay: Alt konular + komut tablosu (ellipsis yok).
fn capture_topic_guide_wide(out: &Path) {
    let mut app = base_app();
    select_topic_guide(&mut app, "terminal-basics");
    widen_commands_detail(&mut app);
    app.focus = PanelFocus::CommandsDetail;
    // Öğrenme sırası uzun — Alt konular + komut tablosunu çerçeveye al.
    let wrap_w = 100usize;
    let concept = app
        .commands_bank
        .concepts
        .iter()
        .find(|c| c.id == "terminal-basics")
        .expect("terminal-basics");
    let lines = nova::ui::guide_detail::topic_guide_lines(&app, concept, wrap_w);
    let scroll = lines
        .iter()
        .position(|l| {
            let t: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
            t.trim() == "Alt konular:" || t.trim() == "Subtopics:"
        })
        .unwrap_or(0) as u16;
    app.commands_detail_scroll = scroll.saturating_sub(1);
    app.status_message =
        "Konu Rehberi · Terminal temelleri — geniş detay; Alt konular + komut tablosu okunur."
            .into();
    dump(&mut app, 180, 46, out.join("preview-topic-guide-wide.json"));
}

/// Borular konusu — KOMUT TABLOSU renkli pill + ayırıcı + öğrenme snippet.
fn capture_topic_guide_table_polish(out: &Path) {
    let mut app = base_app();
    select_topic_guide(&mut app, "shell-pipes-redirection");
    widen_commands_detail(&mut app);
    app.focus = PanelFocus::CommandsDetail;
    let wrap_w = 72usize;
    let concept = app
        .commands_bank
        .concepts
        .iter()
        .find(|c| c.id == "shell-pipes-redirection")
        .expect("shell-pipes-redirection");
    let lines = nova::ui::guide_detail::topic_guide_lines(&app, concept, wrap_w);
    // Ortadan başla: birkaç tablo satırı + öğrenme snippet’leri birlikte görünsün.
    let table_at = lines
        .iter()
        .position(|l| {
            let t: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
            let t = t.trim();
            t.starts_with("KOMUT TABLOSU")
                || t.starts_with("Komut tablosu")
                || t == "Command table:"
        })
        .unwrap_or(0);
    let learn_at = lines
        .iter()
        .position(|l| {
            let t: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
            let t = t.trim();
            t == "ÖĞRENME:" || t == "Learning:"
        })
        .unwrap_or(table_at);
    // Tablo sonuna yakın + öğrenme (örnek `cut … | sort`).
    app.commands_detail_scroll = learn_at.saturating_sub(10) as u16;
    let _ = table_at;
    app.status_message =
        "Konu Rehberi · Borular — komut tablosu cyan/risk pill/ayırıcı; öğrenme snippet renkli."
            .into();
    // Tablo + öğrenme ``snippet`` aynı karede.
    dump(&mut app, 160, 54, out.join("topic-guide-table-polish.json"));
}

/// KOMUT TABLOSU satırları — cyan ad · risk pill · ince ayırıcı (yakın plan).
fn capture_topic_guide_table_rows(out: &Path) {
    let mut app = base_app();
    select_topic_guide(&mut app, "shell-pipes-redirection");
    widen_commands_detail(&mut app);
    app.focus = PanelFocus::CommandsDetail;
    let wrap_w = 72usize;
    let concept = app
        .commands_bank
        .concepts
        .iter()
        .find(|c| c.id == "shell-pipes-redirection")
        .expect("shell-pipes-redirection");
    let lines = nova::ui::guide_detail::topic_guide_lines(&app, concept, wrap_w);
    let scroll = lines
        .iter()
        .position(|l| {
            let t: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
            let t = t.trim();
            t.starts_with("KOMUT TABLOSU")
                || t.starts_with("Komut tablosu")
                || t == "Command table:"
        })
        .unwrap_or(0) as u16;
    app.commands_detail_scroll = scroll.saturating_sub(1);
    app.status_message =
        "Konu Rehberi · KOMUT TABLOSU — cyan ad · risk pill · ince ayırıcı.".into();
    dump(&mut app, 160, 40, out.join("topic-guide-table-rows.json"));
}

/// Aynı konu — Öğrenme bölümüne kaydırılmış (paragraf boşlukları).
fn capture_topic_guide_learning(out: &Path) {
    let mut app = base_app();
    select_topic_guide(&mut app, "terminal-basics");
    widen_commands_detail(&mut app);
    app.focus = PanelFocus::CommandsDetail;
    let wrap_w = 100usize;
    let concept = app
        .commands_bank
        .concepts
        .iter()
        .find(|c| c.id == "terminal-basics")
        .expect("terminal-basics");
    let lines = nova::ui::guide_detail::topic_guide_lines(&app, concept, wrap_w);
    // "Öğrenme:" gövde başlığı — "Öğrenme sırası" ile karışmasın.
    let scroll = lines
        .iter()
        .position(|l| {
            let t: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
            let t = t.trim();
            t == "Öğrenme:" || t == "Learning:"
        })
        .unwrap_or(0) as u16;
    app.commands_detail_scroll = scroll;
    app.status_message =
        "Konu Rehberi · Öğrenme — paragraflı düzen; sıkışık duvar metin değil.".into();
    dump(
        &mut app,
        180,
        46,
        out.join("preview-topic-guide-learning.json"),
    );
}

fn select_topic_guide(app: &mut App, concept_id: &str) {
    app.select_commands_tab();
    assert_eq!(app.commands_mode, CommandsBrowseMode::Start);
    app.commands_filters.clear();
    let idx = app
        .filtered_concepts()
        .iter()
        .position(|c| c.id == concept_id)
        .unwrap_or_else(|| panic!("konu yok: {concept_id}"));
    app.commands_entry_index = idx;
    app.focus = PanelFocus::CommandsList;
}

fn widen_commands_detail(app: &mut App) {
    use nova::config::state::UiScreen;
    let sizes = app.state.file.prefs.pane_sizes.get_mut(UiScreen::Commands);
    sizes.detail_width = Some(nova::ui::DETAIL_PANEL_WIDTH_MAX);
    sizes.list = Some(22);
    sizes.secondary = Some(16);
    sizes.tabs = Some(14);
}

/// Tüm komutlar listesi — ÖRNEK sütunu sözdizimi renkleri (geniş liste).
fn capture_syntax_list(out: &Path) {
    use nova::config::state::UiScreen;
    let mut app = base_app();
    app.select_commands_tab();
    app.set_commands_mode(CommandsBrowseMode::AllCommands);
    app.commit_commands_guide();
    // Dosya kategorisi — ls/cd/grep örnekleri.
    let cats = app.commands_bank_categories();
    if let Some(idx) = cats
        .iter()
        .position(|c| *c == "files" || *c == "filesystem")
    {
        app.commands_category_index = idx;
    }
    let sizes = app.state.file.prefs.pane_sizes.get_mut(UiScreen::Commands);
    sizes.list = Some(56);
    sizes.secondary = Some(18);
    sizes.tabs = Some(16);
    sizes.detail_width = Some(40);
    app.focus = PanelFocus::CommandsList;
    // Seçimi alta al ki üst satırlar renkli ÖRNEK göstersin.
    if app.filtered_bank_commands().len() > 3 {
        app.commands_entry_index = 3;
    }
    app.status_message =
        "Komut Rehberi · Tüm komutlar — ÖRNEK sözdizimi: $ muted · cmd cyan · flag sarı · path yeşil."
            .into();
    dump(&mut app, 160, 40, out.join("syntax-highlight-list.json"));
}

/// ls detay — SÖZDİZİMİ + ÖRNEKLER renkli.
fn capture_syntax_detail(out: &Path) {
    use nova::config::state::UiScreen;
    let mut app = base_app();
    app.select_commands_tab();
    app.set_commands_mode(CommandsBrowseMode::AllCommands);
    app.commit_commands_guide();
    let cats = app.commands_bank_categories();
    if let Some(idx) = cats.iter().position(|c| {
        app.commands_bank
            .by_category(c)
            .iter()
            .any(|cmd| cmd.name == "ls")
    }) {
        app.commands_category_index = idx;
    }
    if let Some(idx) = app
        .filtered_bank_commands()
        .iter()
        .position(|c| c.name == "ls")
    {
        app.commands_entry_index = idx;
    }
    let sizes = app.state.file.prefs.pane_sizes.get_mut(UiScreen::Commands);
    sizes.detail_width = Some(nova::ui::DETAIL_PANEL_WIDTH_MAX);
    sizes.list = Some(18);
    sizes.secondary = Some(16);
    sizes.tabs = Some(14);
    app.focus = PanelFocus::CommandsDetail;
    app.commands_detail_scroll = 0;
    app.status_message =
        "Komut Rehberi · ls — SÖZDİZİMİ / ÖRNEKLER sözdizimi renklendirme; Enter çalıştırmaz."
            .into();
    dump(&mut app, 170, 44, out.join("syntax-highlight-detail.json"));
}

/// Hızlı referans — geniş tablo + filtre satırı (tasarım-2).
fn capture_quick_reference(out: &Path) {
    use nova::config::state::UiScreen;
    let mut app = base_app();
    app.select_commands_tab();
    app.set_commands_mode(CommandsBrowseMode::QuickReference);
    app.commands_quick_category = Some("system".into());
    app.search_query = "system".into();
    let sizes = app.state.file.prefs.pane_sizes.get_mut(UiScreen::Commands);
    sizes.tabs = Some(18);
    sizes.secondary = Some(20);
    app.focus = PanelFocus::CommandsList;
    app.commands_entry_index = 0;
    // Durum satırı bağlam cümlesini göstersin (tasarım-2 alt şeridi).
    app.status_message.clear();
    dump(&mut app, 170, 34, out.join("commands-quick-reference.json"));
}

/// Hızlı referans — kart açık (alt şerit): tasarım-1 kart düzeni.
fn capture_quick_reference_card(out: &Path) {
    use nova::config::state::UiScreen;
    let mut app = base_app();
    app.select_commands_tab();
    app.set_commands_mode(CommandsBrowseMode::QuickReference);
    let sizes = app.state.file.prefs.pane_sizes.get_mut(UiScreen::Commands);
    sizes.tabs = Some(18);
    sizes.secondary = Some(20);
    app.focus = PanelFocus::CommandsList;
    if let Some(idx) = app
        .filtered_bank_commands()
        .iter()
        .position(|c| c.name == "ls")
    {
        app.commands_entry_index = idx;
    }
    // Kart şeridi açık (Enter ile açılır) — tasarım-1 kartı.
    app.commands_quick_card = true;
    app.focus = PanelFocus::CommandsDetail;
    dump(
        &mut app,
        170,
        46,
        out.join("commands-quick-reference-card.json"),
    );
}

/// İlk açılış: “Terminale ne kadar alışkınsın?” seviye sorusu.
fn capture_onboarding(out: &Path) {
    let mut app = base_app();
    app.open_onboarding_if_needed();
    dump(&mut app, 160, 40, out.join("16-onboarding.json"));
}

/// Kısa komut kartı: örnek çıktılar + bu bilgisayara göre kurulum satırı.
fn capture_command_card(out: &Path) {
    let mut app = base_app();
    app.open_command_card("awk");
    app.status_message = "awk · örnekler kolaydan ileriye, her örneğin altında örnek çıktı.".into();
    dump(&mut app, 160, 44, out.join("17-command-card.json"));
}

fn key(app: &mut App, code: crossterm::event::KeyCode) {
    let ev = crossterm::event::KeyEvent::new(code, crossterm::event::KeyModifiers::NONE);
    app.handle_key(ev).expect("tuş");
}

fn search(app: &mut App, q: &str) {
    use crossterm::event::KeyCode;
    key(app, KeyCode::Char('/'));
    for c in q.chars() {
        key(app, KeyCode::Char(c));
    }
    key(app, KeyCode::Enter);
}

/// Niyetle arama: "dosya nasıl sıkıştırılır" → gzip / tar / zip.
fn capture_intent_search(out: &Path) {
    let mut app = base_app();
    app.select_commands_tab();
    search(&mut app, "dosya nasıl sıkıştırılır");
    app.commands_entry_index = 1; // tar
    dump(&mut app, 160, 44, out.join("18-intent-search.json"));
}

/// Linux komut kartında "Windows'ta (PowerShell)" bölümü.
fn capture_windows_section(out: &Path) {
    let mut app = base_app();
    app.open_command_card("tail");
    app.status_message = "tail · Windows karşılığı kartın altında, ayrı bölümde.".into();
    dump(&mut app, 160, 44, out.join("19-windows-section.json"));
}

/// Pratik modu modalı (ipucu açık).
fn capture_practice(out: &Path) {
    use crossterm::event::KeyCode;
    let mut app = base_app();
    app.open_command_card("grep");
    key(&mut app, KeyCode::Char('d'));
    key(&mut app, KeyCode::Char('h'));
    let sandbox = match &mut app.modal {
        nova::app::modal::Modal::Practice(s) => {
            // Ekran görüntüsünde sabit yol.
            let real = s.sandbox.clone();
            s.sandbox = PathBuf::from("/tmp/nova-pratik-4821");
            Some(real)
        }
        _ => None,
    };
    dump(&mut app, 160, 44, out.join("20-practice.json"));
    if let Some(dir) = sandbox {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Kopya kâğıdı modalı: üç komut seçili.
fn capture_cheat_sheet(out: &Path) {
    use crossterm::event::KeyCode;
    let mut app = base_app();
    app.state.file.cheat_sheet = vec!["tar".into(), "grep".into(), "find".into()];
    app.open_command_card("grep");
    key(&mut app, KeyCode::Char('w'));
    if let nova::app::modal::Modal::CheatSheet { message } = &mut app.modal {
        *message = Some("✓ Kaydedildi: ~/Belgeler/nova-kopya-kagidi.pdf".into());
    }
    dump(&mut app, 160, 44, out.join("21-cheat-sheet.json"));
}

fn dump(app: &mut App, width: u16, height: u16, path: PathBuf) {
    app.terminal_size = Some((width, height));
    app.narrow_mode = width < nova::ui::WIDE_MIN_WIDTH;

    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("TestBackend");
    terminal.draw(|f| nova::ui::draw(f, app)).expect("draw");
    let buffer = terminal.backend().buffer();

    let mut cells = Vec::with_capacity((width as usize) * (height as usize));
    for y in 0..height {
        for x in 0..width {
            let cell = &buffer[(x, y)];
            let (fg, bg) = (color_rgba(cell.fg), color_rgba(cell.bg));
            cells.push(serde_json::json!({
                "s": cell.symbol(),
                "fg": fg,
                "bg": bg,
            }));
        }
    }

    let payload = serde_json::json!({
        "width": width,
        "height": height,
        "cells": cells,
        "note": "Nova TestBackend frame — authentic ui::draw output",
    });

    let mut file = fs::File::create(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    file.write_all(serde_json::to_string(&payload).unwrap().as_bytes())
        .expect("yazılamadı");
    eprintln!("wrote {}", path.display());
}

fn color_rgba(c: Color) -> [u8; 4] {
    match c {
        Color::Reset => [0, 0, 0, 0],
        Color::Black => [12, 14, 18, 255],
        Color::Red => [224, 78, 78, 255],
        Color::Green => [72, 180, 110, 255],
        Color::Yellow => [230, 190, 70, 255],
        Color::Blue => [70, 130, 220, 255],
        Color::Magenta => [200, 90, 180, 255],
        Color::Cyan => [0, 229, 255, 255],
        Color::Gray => [160, 168, 180, 255],
        Color::DarkGray => [90, 98, 110, 255],
        Color::LightRed => [255, 120, 120, 255],
        Color::LightGreen => [120, 220, 150, 255],
        Color::LightYellow => [255, 230, 120, 255],
        Color::LightBlue => [120, 180, 255, 255],
        Color::LightMagenta => [240, 140, 220, 255],
        Color::LightCyan => [120, 230, 240, 255],
        Color::White => [236, 240, 245, 255],
        Color::Rgb(r, g, b) => [r, g, b, 255],
        Color::Indexed(i) => indexed_rgba(i),
    }
}

fn indexed_rgba(i: u8) -> [u8; 4] {
    // Basit 256-renk yaklaşık; Nova temaları çoğunlukla named/Rgb kullanır.
    match i {
        0 => [12, 14, 18, 255],
        1 => [224, 78, 78, 255],
        2 => [72, 180, 110, 255],
        3 => [230, 190, 70, 255],
        4 => [70, 130, 220, 255],
        5 => [200, 90, 180, 255],
        6 => [64, 200, 210, 255],
        7 => [200, 205, 210, 255],
        8 => [90, 98, 110, 255],
        9..=15 => color_rgba(match i {
            9 => Color::LightRed,
            10 => Color::LightGreen,
            11 => Color::LightYellow,
            12 => Color::LightBlue,
            13 => Color::LightMagenta,
            14 => Color::LightCyan,
            _ => Color::White,
        }),
        _ => [180, 180, 180, 255],
    }
}
