//! Nova — TUI terminal uygulama başlatıcısı.
//! Giriş noktası. Terminali kurar, uygulamayı çalıştırır ve çıkışta
//! terminalin eski durumuna döndüğünden emin olur.
//!
//! Terminalin geri yüklenmesi (normal çıkış, hata ve panik yolları) ile
//! ilgili tüm mantık [`nova::terminal_guard`] içindedir; bu dosya yalnızca
//! onu sıraya koyar.

use crossterm::terminal::{enable_raw_mode, EnterAlternateScreen};
use crossterm::ExecutableCommand;
use nova::app::{App, AS_ROOT_LANGUAGE};
use nova::error::NovaError;
use nova::terminal_guard::{self, CrosstermState, TerminalGuard};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io::{stdout, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;

/// Gerçek terminali ham moda alıp alt ekrana geçer.
///
/// Her adım, denenmeden önce guard'a bildirilir. Böylece hazırlık bir yerde
/// başarısız olursa veya panik oluşursa yalnızca etkilenmiş adımlar geri alınır.
fn enter_terminal(guard: &mut TerminalGuard<CrosstermState>) -> Result<(), NovaError> {
    // Yazının bir dosyaya ya da başka bir programa gittiği yerde ekran yoktur;
    // Windows'ta ham moda geçiş yine de başarılı olur ve Nova görünmeden bekler.
    if !stdout().is_terminal() {
        let no_screen = std::io::Error::other("çıktısı başka yere yönlendirilmiş");
        return Err(terminal_guard::raw_mode_error(no_screen));
    }
    guard.mark_raw_mode_attempted();
    enable_raw_mode().map_err(terminal_guard::raw_mode_error)?;
    guard.mark_alternate_screen_attempted();
    stdout()
        .execute(EnterAlternateScreen)
        .map_err(terminal_guard::raw_mode_error)?;
    guard.mark_input_attempted();
    terminal_guard::take_input(&mut stdout()).map_err(terminal_guard::raw_mode_error)?;
    Ok(())
}

/// `nova pick`in yazacağı dosya. Dolu bir dosyanın üstüne yazılmaz.
fn empty_file(path: &Path) -> Result<std::fs::File, NovaError> {
    let file = std::fs::OpenOptions::new().write(true).open(path);
    let trouble = match file.and_then(|file| Ok((file.metadata()?.len(), file))) {
        Ok((0, file)) => return Ok(file),
        Ok(_) => "dosya boş değil".to_string(),
        Err(error) => error.to_string(),
    };
    let path = path.display();
    Err(NovaError::Config(format!("'{path}': {trouble}")))
}

/// Kataloğu ve kullanıcı durumunu okuyup uygulamayı çalıştırır. `picking`
/// doğruysa Komutlar'da açılır ve seçilen komutu döndürür.
fn run(picking: bool) -> Result<Option<String>, NovaError> {
    // Kataloğu **terminali hazırlamadan önce** yükle: bozuk bir
    // yapılandırma hatası normal ekranda okunabilir olmalı, alt ekranda
    // kaybolmamalı. Yükleme sırasında hiçbir araç çalıştırılmaz.
    let catalog = nova::catalog::loader::load_default().map_err(|e| {
        let config_hint = nova::config::user_config_path()
            .map(|path| {
                format!(
                    "'{}' dosyasını düzeltip Nova'yı yeniden başlat.",
                    path.display()
                )
            })
            .unwrap_or_else(|| {
                "$HOME bulunamadığı için kullanıcı yapılandırma dosyası belirlenemedi.".to_string()
            });
        NovaError::Config(format!("Araç kataloğu yüklenemedi: {e}\n{config_hint}"))
    })?;

    // Kullanıcı durumunu (favoriler, geçmiş, proje dizinleri) **terminali
    // hazırlamadan önce** oku: bozuk bir durum dosyası yedeklensin ve uyarı
    // normal ekranda görülsün, alt ekranda kaybolmasın.
    let state_path = nova::config::state::state_path();
    let loaded = match state_path.as_deref() {
        Some(path) => nova::config::state::load_state(path),
        None => nova::config::state::StateLoad {
            state: Default::default(),
            warning: Some(nova::config::state::StateWarning::NoHome),
            existed: false,
        },
    };
    let mut app_state = nova::app::state::AppState {
        path: state_path,
        file: loaded.state,
        active_project: None,
        lost_tools: Vec::new(),
    };
    // `config.toml`'daki gelişmiş ayarlar (`[ui] recent_limit`).
    let mut prefs_warning = None;
    // `config.toml`'da tanımlı araçların kimlikleri: bu araçlar Nova'da
    // silinirse dosya yeniden yazılmaz, yalnızca gizlenir.
    let mut config_tool_ids: Vec<String> = Vec::new();
    if let Some(cfg_path) = nova::config::user_config_path() {
        if let Ok(cfg) = nova::config::load_user_config(&cfg_path) {
            config_tool_ids = cfg.tools.iter().map(|t| t.id.clone()).collect();
            if let Some(limit) = cfg.ui.recent_limit {
                let before = app_state.file.prefs.recent_limit_value;
                app_state.set_recent_limit(limit);
                if before.is_none() {
                    prefs_warning = Some(format!("Geçmiş sınırı {} olarak ayarlandı.", limit));
                }
            }
        }
    }
    // Terminali hazırla (ekranı koruyan bir guard ile).
    let mut guard = TerminalGuard::new(CrosstermState);
    terminal_guard::install_panic_hook(guard.progress());
    enter_terminal(&mut guard)?;

    // Ratatui terminalini oluştur.
    let backend = CrosstermBackend::new(stdout());
    let mut terminal = Terminal::new(backend)?;

    // Uygulamayı çalıştır. Durum dosyası yoksa gömülü favoriler tohumlanır.
    let mut app = App::with_state(catalog, app_state, !loaded.existed);
    // GitHub yıldızları önceki açılışlardan: kimliksiz API saatte 60 istekle
    // sınırlı, taze sayı yeniden sorulmaz.
    if let Some(path) = nova::store::stars::cache_path() {
        app.github_stars_cache = nova::store::stars::StarsCache::load(path);
    }
    app.persist_first_run();
    let given = |name: &str| std::env::var(name).ok();
    // Yeni ekranın satırından root olarak açılan Nova da yeni ekranla gelir.
    let classic =
        app.state.file.prefs.classic_view && given(AS_ROOT_LANGUAGE).is_none() && !picking;
    if classic {
        app.open_onboarding_if_needed();
    } else {
        app.show_pages();
        app.opened_as_root(given);
        if picking {
            app.pick_a_command();
        }
    }
    app.set_config_tool_ids(config_tool_ids);
    app.safe_marks = nova::ui::glyphs::for_this_terminal();
    let mut notes = app.starting_notes(loaded.warning);
    if classic {
        notes.extend(prefs_warning);
    }
    if !notes.is_empty() {
        app.status_message = notes.join(" ");
    }
    // Başlangıç terminal boyutuna göre dar/geniş modu ayarla.
    if let Ok(size) = terminal.size() {
        app.terminal_size = Some((size.width, size.height));
        app.narrow_mode = size.width < nova::ui::WIDE_MIN_WIDTH;
        if app.narrow_mode {
            app.focus = nova::app::PanelFocus::Tool;
        }
    }
    app.run(&mut terminal)?;

    // Self-update sonrası: önce terminali geri yükle, sonra yeni ikiliyi exec et.
    // Guard Drop / elle restore ham moda bozulmuş bir oturum bırakmaz; exec
    // başarısızsa süreç ayakta kalır ve hata normal ekranda basılır.
    let restart = app.pending_self_restart.take();
    drop(terminal);
    guard.restore();
    if let Some(binary) = restart {
        if let Err(err) = nova::update::restart_into(&binary) {
            return Err(NovaError::Internal(err));
        }
    }

    Ok(app.picked.take().flatten())
}

/// Komut satırı alt komutu: arayüz açılmadan çalışır ve çıkar.
fn run_cli(command: Result<nova::cli::CliCommand, String>) -> ! {
    use nova::cli::{CliCommand, CliContext, RealSystem};
    let mut sys = RealSystem;
    let command = match command {
        Ok(command) => command,
        Err(message) => {
            eprintln!("nova: {message}");
            std::process::exit(nova::cli::EXIT_USAGE);
        }
    };
    let state_path = nova::config::state::state_path();
    let home = nova::config::home_dir();
    let needs_catalogs = matches!(
        command,
        CliCommand::List { .. }
            | CliCommand::Launch { .. }
            | CliCommand::StoreSearch { .. }
            | CliCommand::Install { .. }
    );
    let mut ctx = CliContext {
        catalog: Default::default(),
        store: Default::default(),
        state_path,
        home,
        cwd: std::env::current_dir().unwrap_or_default(),
        hidden: Vec::new(),
    };
    if needs_catalogs {
        // Arayüzle aynı kaynaklar; ağ çağrısı yok (Mağaza: son imzalı kopya
        // ya da gömülü katalog).
        ctx.catalog = match nova::catalog::loader::load_default() {
            Ok(catalog) => catalog,
            Err(e) => {
                eprintln!("nova: araç kataloğu yüklenemedi: {e}");
                std::process::exit(nova::cli::EXIT_USAGE);
            }
        };
        ctx.store = nova::store::loader::load_store();
        if let Some(path) = ctx.state_path.clone() {
            match nova::config::transfer::read_state(&path) {
                Ok((state, _)) => ctx = ctx.with_state(&state),
                Err(e) => eprintln!("nova: uyarı: {e}; özel araçlar atlandı."),
            }
        }
    }
    std::process::exit(nova::cli::execute(command, &ctx, &mut sys));
}

/// Ana giriş noktası.
fn main() -> ExitCode {
    match start() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Nova: {error}");
            ExitCode::FAILURE
        }
    }
}

fn start() -> Result<ExitCode, NovaError> {
    // Başka iş parçacığı yokken: ortam değişkeni ancak şimdi değiştirilir.
    nova::process::find_system_programs();
    nova::process::leave_the_shell_to_others();
    let all: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let mut args = all.clone().into_iter();
    if args.next().as_deref()
        == Some(std::ffi::OsStr::new(
            nova::launcher::INTERNAL_PAGER_ARGUMENT,
        ))
    {
        let pager = args.next().ok_or_else(|| {
            NovaError::Launcher("dahili sayfalayıcı programı belirtilmedi".into())
        })?;
        let help_file = args
            .next()
            .ok_or_else(|| NovaError::Launcher("dahili sayfalayıcı dosyası belirtilmedi".into()))?;
        if args.next().is_some() {
            return Err(NovaError::Launcher(
                "dahili sayfalayıcıya fazla argüman verildi".into(),
            ));
        }
        nova::launcher::run_internal_pager(Path::new(&pager), Path::new(&help_file))?;
        return Ok(ExitCode::SUCCESS);
    }
    match nova::cli::parse(&all) {
        Some(Ok(nova::cli::CliCommand::Pick(path))) => {
            let mut file = empty_file(&path)?;
            // Seçmeden çıkılırsa kabuk satırına dokunmaz.
            let Some(command) = run(true)? else {
                return Ok(ExitCode::FAILURE);
            };
            file.write_all(command.as_bytes())?;
        }
        Some(command) => run_cli(command),
        None => {
            run(false)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    #[test]
    fn main_module_compiles() {
        // Bu test sadece modülün derlendiğini doğrular.
    }
}
