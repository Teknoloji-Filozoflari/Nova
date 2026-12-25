//! Nova'nın kendi tamamlama betikleri ve man sayfası, gerçek kabuklarla.
//!
//! Kabuklar yalıtılmış bir ev dizininde ve yalnızca sahte bir `nova`
//! içeren PATH ile çalışır (araç kimliklerini o verir). Sistemde zsh, fish
//! ya da groff yoksa ilgili test bir not yazıp geçer; bash her Linux CI
//! makinesinde vardır. Ağ ve kurulum yok.

#![cfg_attr(windows, allow(dead_code))]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn asset(rel: &str) -> PathBuf {
    Path::new(ROOT).join("assets").join(rel)
}

fn isolated(name: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("saat")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("nova-{name}-{}-{nonce}", std::process::id()));
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).expect("geçici dizin");
    // `nova list` yerine geçen sahte program.
    let fake = bin.join("nova");
    std::fs::write(
        &fake,
        "#!/bin/sh\nprintf 'btop\\tBtop\\tSistem\\nbat\\tBat\\tDosya\\n'\n",
    )
    .expect("sahte nova");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    dir
}

fn find(program: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join(program))
            .find(|p| p.is_file())
    })
}

fn shell(program: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(program)
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LANG", "C.UTF-8")
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", home.join("bin").display()),
        )
        .output()
        .expect("kabuk başlamalı")
}

fn lines(out: &Output) -> Vec<String> {
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut v: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    v.sort();
    v
}

#[cfg(unix)]
#[test]
fn bash_completes_commands_tools_and_options() {
    let Some(bash) = find("bash") else {
        eprintln!("bash yok, atlandı");
        return;
    };
    let home = isolated("comp-bash");
    let script = asset("shell/nova.bash");
    let complete = |words: &str| {
        let cmd = format!(
            "source '{}'; COMP_WORDS=({words}); COMP_CWORD=$((${{#COMP_WORDS[@]}} - 1)); \
             _nova; printf '%s\\n' \"${{COMPREPLY[@]}}\"",
            script.display()
        );
        lines(&shell(&bash, &home, &["--norc", "--noprofile", "-c", &cmd]))
    };
    assert_eq!(complete("nova li"), vec!["list"]);
    assert_eq!(complete("nova co"), vec!["completions"]);
    assert_eq!(complete("nova launch b"), vec!["bat", "btop"]);
    assert_eq!(complete("nova launch btop ''"), vec!["--"]);
    // '--' sonrası araca aittir.
    assert_eq!(complete("nova launch btop -- ''"), vec![""]);
    assert_eq!(complete("nova store ''"), vec!["search"]);
    assert_eq!(complete("nova install x --"), vec!["--yes"]);
    assert_eq!(complete("nova import --d"), vec!["--dry-run"]);
    assert_eq!(complete("nova completions ''"), vec!["bash", "fish", "zsh"]);
    let _ = std::fs::remove_dir_all(home);
}

#[cfg(unix)]
#[test]
fn fish_completes_commands_tools_and_options() {
    let Some(fish) = find("fish") else {
        eprintln!("fish yok, atlandı");
        return;
    };
    let home = isolated("comp-fish");
    let script = asset("shell/nova.fish");
    let check = shell(&fish, &home, &["--no-execute", &script.to_string_lossy()]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    let complete = |line: &str| {
        let cmd = format!(
            "source '{}'; complete -C '{line}' | string replace -r '\\t.*' ''; true",
            script.display()
        );
        lines(&shell(&fish, &home, &["--no-config", "-c", &cmd]))
    };
    assert_eq!(complete("nova li"), vec!["list"]);
    assert_eq!(complete("nova launch b"), vec!["bat", "btop"]);
    assert_eq!(complete("nova list --"), vec!["--all"]);
    assert_eq!(complete("nova store "), vec!["search"]);
    assert_eq!(complete("nova completions "), vec!["bash", "fish", "zsh"]);
    let _ = std::fs::remove_dir_all(home);
}

#[cfg(unix)]
#[test]
fn zsh_completion_parses() {
    let Some(zsh) = find("zsh") else {
        eprintln!("zsh yok, atlandı");
        return;
    };
    let home = isolated("comp-zsh");
    let out = shell(
        &zsh,
        &home,
        &["-n", &asset("shell/_nova").to_string_lossy()],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = std::fs::remove_dir_all(home);
}

#[cfg(unix)]
#[test]
fn man_page_has_no_groff_warnings() {
    let Some(groff) = find("groff") else {
        eprintln!("groff yok, atlandı");
        return;
    };
    let home = isolated("man-lint");
    let page = asset("man/nova.1");
    let out = shell(
        &groff,
        &home,
        &["-k", "-man", "-Tutf8", "-ww", "-z", &page.to_string_lossy()],
    );
    assert!(out.status.success());
    assert!(
        out.stderr.is_empty(),
        "groff uyarıları: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn the_binary_prints_the_same_files_that_packages_ship() {
    let home = isolated("comp-binary");
    for (args, file) in [
        (&["completions", "bash"][..], "shell/nova.bash"),
        (&["completions", "zsh"][..], "shell/_nova"),
        (&["completions", "fish"][..], "shell/nova.fish"),
        (&["man"][..], "man/nova.1"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_nova"))
            .args(args)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("NOVA_STATE", home.join("state.toml"))
            .env("NOVA_STORE_CATALOG_DISABLE_REMOTE", "1")
            .output()
            .expect("nova başlamalı");
        assert!(out.status.success(), "{args:?}");
        assert_eq!(out.stdout, std::fs::read(asset(file)).unwrap(), "{args:?}");
    }
    let _ = std::fs::remove_dir_all(home);
}
