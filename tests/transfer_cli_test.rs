//! `nova export` / `nova import` uçtan uca: yalıtılmış HOME ve durum dosyasıyla
//! ikili çalıştırılır; ağ ve gerçek kullanıcı yapılandırması kullanılmaz.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn isolated(name: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be after UNIX epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("nova-{name}-{}-{nonce}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("isolated dir");
    dir
}

fn nova(home: &Path, state: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nova"))
        .args(args)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("xdg-config"))
        .env("NOVA_STATE", state)
        .stdin(Stdio::null())
        .output()
        .expect("Nova binary should start")
}

#[test]
fn export_then_import_moves_favorites_to_a_fresh_machine() {
    let old = isolated("transfer-old");
    let old_state = old.join("state.toml");
    std::fs::write(
        &old_state,
        "favorites = [\"btop\"]\ncommand_favorites = [\"git-status\"]\n\n[prefs]\ntheme = \"nord\"\n",
    )
    .expect("old state fixture");

    let backup = old.join("yedek").join("nova.toml");
    let out = nova(&old, &old_state, &["export", backup.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::fs::read_to_string(&backup).expect("backup written");
    assert!(text.contains("btop") && text.contains("nord"), "{text}");

    // Var olan dosyanın üzerine --force olmadan yazılmaz.
    let again = nova(&old, &old_state, &["export", backup.to_str().unwrap()]);
    assert!(!again.status.success());

    let new = isolated("transfer-new");
    let new_state = new.join("state.toml");

    let dry = nova(
        &new,
        &new_state,
        &["import", "--dry-run", backup.to_str().unwrap()],
    );
    assert!(
        dry.status.success(),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    assert!(String::from_utf8_lossy(&dry.stdout).contains("favori araç"));
    assert!(!new_state.exists(), "dry run must not write state");

    let real = nova(&new, &new_state, &["import", backup.to_str().unwrap()]);
    assert!(
        real.status.success(),
        "{}",
        String::from_utf8_lossy(&real.stderr)
    );
    let imported = std::fs::read_to_string(&new_state).expect("state written");
    assert!(
        imported.contains("btop") && imported.contains("git-status"),
        "{imported}"
    );
    assert!(imported.contains("nord"), "{imported}");

    // Standart çıktıya dışa aktarma da aynı içeriği verir.
    let stdout = nova(&new, &new_state, &["export"]);
    assert!(stdout.status.success());
    assert!(String::from_utf8_lossy(&stdout.stdout).contains("btop"));

    let _ = std::fs::remove_dir_all(old);
    let _ = std::fs::remove_dir_all(new);
}

#[test]
fn import_without_a_file_explains_usage_and_fails() {
    let home = isolated("transfer-usage");
    let out = nova(&home, &home.join("state.toml"), &["import"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Kullanım"));
    let _ = std::fs::remove_dir_all(home);
}
