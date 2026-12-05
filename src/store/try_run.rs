//! Mağaza: **kurmadan dene**.
//!
//! Bazı paket yöneticileri bir aracı kalıcı kurmadan, geçici bir ortamda
//! tek seferlik çalıştırabilir: `npx`, `uvx`, `pipx run`. Bu modül bir Mağaza
//! kaydından bu çalıştırma için kabuksuz argv üretir. Nova komutu yalnızca
//! kullanıcı onayından sonra, yeni bir terminal sekmesinde başlatır.

use super::{InstallMethod, StoreEntry};

/// `install_command` içinden paket adını bulur (`install` / `i` sonrasındaki
/// ilk bayrak olmayan argüman). Boşluk veya kabuk karakteri içeren adlar
/// reddedilir: argv kabuksuz olsa da paket adı tek bir belirteç olmalıdır.
fn package_name(install: &[String]) -> Option<String> {
    let pos = install.iter().position(|a| a == "install" || a == "i")?;
    let pkg = install[pos + 1..].iter().find(|a| !a.starts_with('-'))?;
    let ok = !pkg.is_empty()
        && pkg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@/._-=<>~[],".contains(c));
    ok.then(|| pkg.clone())
}

/// Kurmadan çalıştırma argv'si. `has` bir programın PATH'te olup olmadığını
/// söyler (testte sahte, uygulamada gerçek tespit).
///
/// - npm → `npx -y -p <paket> <program>`
/// - pipx / uv → `uvx --from <paket> <program>`, uvx yoksa
///   `pipx run --spec <paket> <program>`
/// - diğerleri (pacman, apt, cargo, arşiv…) → `None`: geçici çalıştırma yok.
pub fn try_argv(entry: &StoreEntry, has: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    let exe = entry.executable.trim();
    if exe.is_empty() || exe.contains(char::is_whitespace) {
        return None;
    }
    let pkg = package_name(entry.install_command.as_deref()?)?;
    let argv: Vec<&str> = match entry.install_method {
        InstallMethod::Npm if has("npx") => vec!["npx", "-y", "-p", &pkg, exe],
        InstallMethod::Pipx | InstallMethod::Uv if has("uvx") => {
            vec!["uvx", "--from", &pkg, exe]
        }
        InstallMethod::Pipx | InstallMethod::Uv if has("pipx") => {
            vec!["pipx", "run", "--spec", &pkg, exe]
        }
        _ => return None,
    };
    Some(argv.into_iter().map(String::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(method: InstallMethod, cmd: &[&str], exe: &str) -> StoreEntry {
        StoreEntry {
            id: "x".into(),
            name: "X".into(),
            executable: exe.into(),
            install_method: method,
            install_command: Some(cmd.iter().map(|s| s.to_string()).collect()),
            ..StoreEntry::default()
        }
    }

    #[test]
    fn npm_uses_npx_with_package_and_binary() {
        let e = entry(
            InstallMethod::Npm,
            &["npm", "install", "-g", "@anthropic-ai/claude-code"],
            "claude",
        );
        assert_eq!(
            try_argv(&e, |p| p == "npx").unwrap(),
            ["npx", "-y", "-p", "@anthropic-ai/claude-code", "claude"]
        );
        assert!(try_argv(&e, |_| false).is_none(), "npx yoksa deneme yok");
    }

    #[test]
    fn pipx_prefers_uvx_then_pipx_run() {
        let e = entry(
            InstallMethod::Pipx,
            &["pipx", "install", "shell-gpt"],
            "sgpt",
        );
        assert_eq!(
            try_argv(&e, |_| true).unwrap(),
            ["uvx", "--from", "shell-gpt", "sgpt"]
        );
        assert_eq!(
            try_argv(&e, |p| p == "pipx").unwrap(),
            ["pipx", "run", "--spec", "shell-gpt", "sgpt"]
        );
    }

    #[test]
    fn system_package_managers_have_no_try() {
        let e = entry(
            InstallMethod::Pacman,
            &["sudo", "pacman", "-S", "btop"],
            "btop",
        );
        assert!(try_argv(&e, |_| true).is_none());
        let c = entry(InstallMethod::Cargo, &["cargo", "install", "ripgrep"], "rg");
        assert!(try_argv(&c, |_| true).is_none());
    }

    #[test]
    fn rejects_package_names_with_shell_characters() {
        let e = entry(InstallMethod::Npm, &["npm", "i", "-g", "foo;rm"], "foo");
        assert!(try_argv(&e, |_| true).is_none());
    }
}
