//! Nova Desktop (prototip): Nova'yı kendi penceresinde çalıştırır.
//!
//! Pencere açılınca ilk sekmede `nova` çalışır. Nova bir araç başlatınca
//! `nova-desktop open-tab …` ile bu pencereden yeni sekme ister.

mod app;
mod fonts;
mod glyphs;
mod input;
mod ipc;
mod palette;
mod procs;
mod pty;
mod session;
mod view;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
Nova Desktop (prototip) — Nova'nın kendi penceresi

  nova-desktop [--nova <yol>]
  nova-desktop open-tab --cwd <dizin> -- <program> [argüman…]

  --nova <yol>   Çalıştırılacak nova ikilisi (varsayılan: bu programın
                 yanındaki, yoksa PATH'teki nova)
  open-tab       Çalışan pencerede sekme açar (Nova bunu kendisi kullanır)

Yazı tipi: NOVA_DESKTOP_FONT=\"JetBrains Mono\" nova-desktop";

fn main() -> ExitCode {
    match run(std::env::args_os().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("nova-desktop: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let mut nova = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("open-tab") => {
                let request = ipc::OpenTab::from_cli(args)?;
                let socket = std::env::var_os(ipc::SOCKET_ENV)
                    .ok_or("open-tab yalnızca Nova Desktop sekmesinin içinden çalışır")?;
                return ipc::send(Path::new(&socket), &request);
            }
            Some("--nova") => nova = Some(PathBuf::from(args.next().ok_or(USAGE)?)),
            Some("--help" | "-h") => {
                println!("{USAGE}");
                return Ok(());
            }
            Some("--version" | "-V") => {
                println!("nova-desktop {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            _ => return Err(format!("bilinmeyen argüman: {arg:?}\n\n{USAGE}")),
        }
    }
    let nova = match nova {
        Some(path) => std::path::absolute(&path)
            .ok()
            .filter(|p| p.is_file())
            .ok_or_else(|| format!("nova bulunamadı: '{}'", path.display()))?,
        None => find_nova().ok_or("nova bulunamadı; yolunu --nova ile verin")?,
    };

    // Pencere tmux/kitty içinden açıldıysa sekmelerdeki programlar kendini orada sanmasın.
    for name in [
        "TMUX",
        "TMUX_PANE",
        "STY",
        "KITTY_WINDOW_ID",
        "TERM_PROGRAM",
    ] {
        std::env::remove_var(name);
    }

    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Nova")
        .with_app_id("nova-desktop")
        .with_inner_size([1100.0, 720.0])
        .with_min_inner_size([480.0, 320.0]);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "nova-desktop",
        options,
        Box::new(|cc| {
            fonts::install(&cc.egui_ctx);
            Ok(Box::new(app::App::new(&cc.egui_ctx, nova)?))
        }),
    )
    .map_err(|e| format!("pencere açılamadı: {e}"))
}

/// Bu programın yanındaki, yoksa PATH'teki `nova`.
fn find_nova() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::iter::once(beside)
        .chain(std::env::split_paths(&path))
        .map(|dir| dir.join("nova"))
        .find(|p| p.is_absolute() && p.is_file())
}
