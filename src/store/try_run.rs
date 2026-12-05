//! Mağaza: **kurmadan dene**.
//!
//! Bazı paket yöneticileri bir aracı kalıcı kurmadan, geçici bir ortamda
//! tek seferlik çalıştırabilir: `npx`, `uvx`, `pipx run`, `nix shell`. Bu modül
//! bir Mağaza kaydından (birincil kurulum komutu ya da `install_notes`
//! satırları) bu çalıştırma için kabuksuz argv üretir. Nova komutu yalnızca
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
/// - nix → `nix shell nixpkgs#<attr> -c <program>`
/// - diğerleri (pacman, apt, cargo, arşiv…) → `None`: geçici çalıştırma yok.
///
/// Önce birincil kurulum komutu, sonra `install_notes` içindeki npm,
/// pipx/uv ve nix satırları denenir.
pub fn try_argv(entry: &StoreEntry, has: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    let exe = entry.executable.trim();
    if exe.is_empty() || exe.contains(char::is_whitespace) {
        return None;
    }
    let mut plans: Vec<(InstallMethod, Vec<String>)> = Vec::new();
    if let Some(cmd) = entry.install_command.as_deref() {
        plans.push((entry.install_method, cmd.to_vec()));
    }
    if let Some(notes) = entry.install_notes.as_deref() {
        let mut extra = super::host::parse_notes_options(notes);
        extra.sort_by_key(|p| match p.method {
            InstallMethod::Npm => 0,
            InstallMethod::Uv | InstallMethod::Pipx => 1,
            InstallMethod::Nix => 2,
            _ => 3,
        });
        plans.extend(extra.into_iter().map(|p| (p.method, p.argv)));
    }
    plans
        .iter()
        .find_map(|(method, cmd)| argv_for(*method, cmd, exe, &has))
}

fn argv_for(
    method: InstallMethod,
    install: &[String],
    exe: &str,
    has: &impl Fn(&str) -> bool,
) -> Option<Vec<String>> {
    let argv: Vec<String> = match method {
        InstallMethod::Nix if has("nix") => {
            let attr = super::host::nix_attr(install)?;
            let mut v = vec!["nix".to_string()];
            v.extend(super::NIX_FEATURE_ARGS.iter().map(|s| s.to_string()));
            v.extend([
                "shell".to_string(),
                format!("nixpkgs#{attr}"),
                "-c".to_string(),
                exe.to_string(),
            ]);
            v
        }
        InstallMethod::Npm if has("npx") => {
            let pkg = package_name(install)?;
            ["npx", "-y", "-p", &pkg, exe].map(String::from).to_vec()
        }
        InstallMethod::Pipx | InstallMethod::Uv if has("uvx") => {
            let pkg = package_name(install)?;
            ["uvx", "--from", &pkg, exe].map(String::from).to_vec()
        }
        InstallMethod::Pipx | InstallMethod::Uv if has("pipx") => {
            let pkg = package_name(install)?;
            ["pipx", "run", "--spec", &pkg, exe]
                .map(String::from)
                .to_vec()
        }
        _ => return None,
    };
    Some(argv)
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
    fn notes_lines_give_try_for_system_packages() {
        let mut e = entry(
            InstallMethod::Pacman,
            &["sudo", "pacman", "-S", "btop"],
            "btop",
        );
        e.install_notes =
            Some("pacman: sudo pacman -S btop\nnix: nix profile install nixpkgs#btop\n".into());
        assert_eq!(
            try_argv(&e, |p| p == "nix").unwrap(),
            [
                "nix",
                "--extra-experimental-features",
                "nix-command flakes",
                "shell",
                "nixpkgs#btop",
                "-c",
                "btop"
            ]
        );
        assert!(try_argv(&e, |p| p == "npx").is_none());

        e.install_notes =
            Some("pipx: pipx install glances\nnix: nix profile install nixpkgs#glances\n".into());
        e.executable = "glances".into();
        assert_eq!(
            try_argv(&e, |_| true).unwrap(),
            ["uvx", "--from", "glances", "glances"],
            "pipx satırı nix'ten önce gelir"
        );
    }

    #[test]
    fn nix_attr_with_shell_characters_is_refused() {
        let mut e = entry(InstallMethod::Manual, &[], "x");
        e.install_command = None;
        e.install_notes = Some("nix: nix profile install nixpkgs#x;rm\n".into());
        assert!(try_argv(&e, |_| true).is_none());
    }

    #[test]
    fn rejects_package_names_with_shell_characters() {
        let e = entry(InstallMethod::Npm, &["npm", "i", "-g", "foo;rm"], "foo");
        assert!(try_argv(&e, |_| true).is_none());
    }
}
