//! `nova` alt komutları uçtan uca: yalıtılmış HOME, boş PATH. Hiçbir şey
//! kurulmaz, ağa çıkılmaz (Mağaza gömülü katalogdan okunur).

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn isolated(name: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be after UNIX epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("nova-{name}-{}-{nonce}", std::process::id()));
    std::fs::create_dir_all(dir.join("bos-path")).expect("isolated dir");
    dir
}

fn nova(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nova"))
        .args(args)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("xdg-config"))
        .env("XDG_DATA_HOME", home.join("xdg-data"))
        .env("NOVA_STATE", home.join("state.toml"))
        .env("NOVA_STORE_CATALOG_DISABLE_REMOTE", "1")
        // Hiçbir araç "kurulu" görünmesin; gerçek program çalışmasın.
        .env("PATH", home.join("bos-path"))
        .stdin(Stdio::null())
        .output()
        .expect("Nova binary should start")
}

#[test]
fn version_and_help_print_without_opening_the_interface() {
    let home = isolated("cli-version");
    let out = nova(&home, &["--version"]);
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("nova {}\n", env!("CARGO_PKG_VERSION"))
    );
    let help = nova(&home, &["help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("nova store search"));
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn unknown_commands_fail_with_usage_instead_of_opening_the_interface() {
    let home = isolated("cli-unknown");
    let out = nova(&home, &["frobnicate"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("Bilinmeyen komut: frobnicate"), "{err}");
    assert!(
        !err.contains("terminal ham moda"),
        "arayüz açılmamalı: {err}"
    );
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn store_search_reads_the_builtin_catalog() {
    let home = isolated("cli-search");
    let out = nova(&home, &["store", "search", "ripgrep"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.lines().next().unwrap_or("").starts_with("ripgrep\t"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn install_from_a_script_needs_yes_and_installs_nothing() {
    let home = isolated("cli-install");
    let out = nova(&home, &["install", "ripgrep"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).contains("kurulsun mu?"));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--yes"));
    assert!(!home.join("state.toml").exists());
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn launch_of_a_missing_tool_fails_without_running_anything() {
    let home = isolated("cli-launch");
    let out = nova(&home, &["launch", "btop"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("kurulu değil"));
    let _ = std::fs::remove_dir_all(home);
}
