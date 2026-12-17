//! Ek dosyalar: yalnızca geçici dizinlerde; HOME ve XDG'ye dokunulmaz.

use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "nova-extras-{tag}-{}-{nanos}-{n}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(root: &Path, rel: &str, content: &[u8]) -> PathBuf {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    path
}

const MAN: &[u8] = b".TH RG 1\n.SH NAME\nrg\n";
const GZ: &[u8] = &[0x1f, 0x8b, 8, 0, 0, 0, 0, 0];
const ZSH: &[u8] = b"#compdef rg\n_rg() {}\n";
const BASH: &[u8] = b"complete -F _rg rg\n";
const FISH: &[u8] = b"complete -c rg -l help\n";

fn kinds(found: &[Extra]) -> Vec<(ExtraKind, String)> {
    found
        .iter()
        .map(|e| (e.kind, e.target_name.clone()))
        .collect()
}

#[test]
fn finds_ripgrep_style_layout() {
    let root = temp_dir("rg");
    write(&root, "ripgrep-14/rg", b"\x7fELF");
    write(&root, "ripgrep-14/doc/rg.1", MAN);
    write(&root, "ripgrep-14/complete/rg.bash", BASH);
    write(&root, "ripgrep-14/complete/_rg", ZSH);
    write(&root, "ripgrep-14/complete/rg.fish", FISH);
    write(&root, "ripgrep-14/README.md", b"# rg\n");
    let found = discover(&root, "rg");
    assert_eq!(
        kinds(&found),
        vec![
            (ExtraKind::Bash, "rg".into()),
            (ExtraKind::Zsh, "_rg".into()),
            (ExtraKind::Fish, "rg.fish".into()),
            (ExtraKind::Man(1), "rg.1".into()),
        ]
    );
}

#[test]
fn finds_eza_style_layout_and_compressed_pages() {
    let root = temp_dir("eza");
    write(&root, "completions/bash/eza", BASH);
    write(&root, "completions/zsh/_eza", b"#compdef eza\n");
    write(&root, "man/eza.1.gz", GZ);
    write(&root, "man/eza_colors.5", b".TH EZA_COLORS 5\n");
    let found = discover(&root, "eza");
    let got = kinds(&found);
    assert!(got.contains(&(ExtraKind::Bash, "eza".into())), "{got:?}");
    assert!(got.contains(&(ExtraKind::Zsh, "_eza".into())), "{got:?}");
    assert!(
        got.contains(&(ExtraKind::Man(1), "eza.1.gz".into())),
        "{got:?}"
    );
    assert!(
        got.contains(&(ExtraKind::Man(5), "eza_colors.5".into())),
        "{got:?}"
    );
}

#[test]
fn bat_style_zsh_file_is_renamed_to_an_underscore_function() {
    let root = temp_dir("bat");
    write(&root, "autocomplete/bat.zsh", b"#compdef bat\n");
    assert_eq!(
        kinds(&discover(&root, "bat")),
        vec![(ExtraKind::Zsh, "_bat".into())]
    );
}

#[test]
fn rejects_files_whose_content_does_not_match() {
    let root = temp_dir("bad");
    write(&root, "rg.1", b"not roff at all\n");
    write(&root, "rg.2.gz", b"plain text");
    write(&root, "_rg", b"# not a compdef\n");
    write(&root, "rg.bash", b"\x7fELF\0\0");
    write(&root, "notes.10", MAN); // iki haneli bölüm yok
    write(&root, "rg", BASH); // bash dizininde değil: ikilinin kendisi olabilir
    assert!(discover(&root, "rg").is_empty());
}

#[test]
fn ignores_other_commands_and_unsafe_names() {
    let root = temp_dir("other");
    write(&root, "complete/fd.bash", BASH);
    write(&root, "complete/_fd", ZSH);
    assert!(discover(&root, "rg").is_empty());
    assert!(discover(&root, "../rg").is_empty());
    assert!(discover(&root, "").is_empty());
}

#[cfg(unix)]
#[test]
fn does_not_follow_symlinks() {
    let root = temp_dir("link");
    let outside = temp_dir("outside");
    write(&outside, "rg.1", MAN);
    std::os::unix::fs::symlink(outside.join("rg.1"), root.join("rg.1")).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("doc")).unwrap();
    assert!(discover(&root, "rg").is_empty());
}

#[test]
fn places_into_the_shell_directories_under_data_dir() {
    let root = temp_dir("src");
    let data = temp_dir("data");
    write(&root, "doc/rg.1", MAN);
    write(&root, "complete/rg.bash", BASH);
    write(&root, "complete/_rg", ZSH);
    write(&root, "complete/rg.fish", FISH);
    let placed = place(&discover(&root, "rg"), &data, &[]);
    assert!(placed.skipped.is_empty(), "{:?}", placed.skipped);
    for (rel, content) in [
        ("man/man1/rg.1", MAN),
        ("bash-completion/completions/rg", BASH),
        ("zsh/site-functions/_rg", ZSH),
        ("fish/vendor_completions.d/rg.fish", FISH),
    ] {
        assert_eq!(fs::read(data.join(rel)).unwrap(), content, "{rel}");
    }
    assert_eq!(placed.summary().as_deref(), Some("man 1, bash, zsh, fish"));
    assert_eq!(placed.paths().len(), 4);
}

#[test]
fn never_overwrites_a_file_it_does_not_own_but_refreshes_its_own() {
    let root = temp_dir("own-src");
    let data = temp_dir("own-data");
    write(&root, "complete/rg.bash", BASH);
    let users = write(&data, "bash-completion/completions/rg", b"# kendi dosyam\n");
    let extras = discover(&root, "rg");

    let placed = place(&extras, &data, &[]);
    assert!(placed.placed.is_empty());
    assert_eq!(placed.skipped.len(), 1);
    assert_eq!(fs::read(&users).unwrap(), b"# kendi dosyam\n");

    // Önceki kurulum bu yolu yazmışsa (manifest) yenilenir.
    let placed = place(&extras, &data, std::slice::from_ref(&users));
    assert_eq!(placed.paths(), vec![users.clone()]);
    assert_eq!(fs::read(&users).unwrap(), BASH);
}

#[test]
fn remove_deletes_only_listed_files_in_known_directories() {
    let data = temp_dir("rm");
    let man = write(&data, "man/man1/rg.1", MAN);
    let zsh = write(&data, "zsh/site-functions/_rg", ZSH);
    let other = write(&data, "notes/rg.1", MAN);
    let manx = write(&data, "man/man0/rg.0", MAN);
    let kept = write(&data, "man/man1/fd.1", MAN);
    remove(&[man.clone(), zsh.clone(), other.clone(), manx.clone()]);
    assert!(!man.exists() && !zsh.exists());
    assert!(other.exists(), "bilinmeyen dizin");
    assert!(manx.exists(), "man0 geçerli bölüm değil");
    assert!(kept.exists(), "listede yok");
}

#[test]
fn man_section_parsing() {
    assert_eq!(man_section("rg.1"), Some(1));
    assert_eq!(man_section("eza_colors.5.gz"), Some(5));
    assert_eq!(man_section("a.b.8"), Some(8));
    for no in ["rg", "rg.0", "rg.10", ".1", "rg.1x", "rg.gz"] {
        assert_eq!(man_section(no), None, "{no}");
    }
}
