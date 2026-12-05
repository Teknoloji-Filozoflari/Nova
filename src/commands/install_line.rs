//! Komut kartı: **bu bilgisayara göre kurulum satırı**.
//!
//! Nova-Commands her komut için `package_refs` tutar (pacman / apt / dnf /
//! nix …, hangi dağıtımlarda geçerli olduğuyla). Bu modül host dağıtımını
//! `/etc/os-release` üzerinden tanır ve karta yalnızca o dağıtıma uyan tek
//! kurulum komutunu üretir. Eşleşme yoksa `None`: başka dağıtımın komutu
//! sessizce önerilmez.

use crate::commands::bank::CommandEntry;

/// `os-release` içeriğinden banka dağıtım kimliği (ör. `arch`, `ubuntu`).
///
/// Önce `ID`, sonra `ID_LIKE` belirteçleri bilinen kimliklerle eşlenir;
/// ör. EndeavourOS → `arch`, Linux Mint → `ubuntu`, Rocky → `fedora` değil
/// (`rhel` ailesi bankada ayrı tutulmadığı için eşlenmez).
pub fn distro_from_os_release(text: &str) -> Option<String> {
    const KNOWN: &[&str] = &[
        "arch", "debian", "ubuntu", "fedora", "nixos", "alpine", "void", "gentoo", "opensuse",
    ];
    let mut id = None;
    let mut id_like = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("ID=") {
            id = Some(unquote(rest).to_ascii_lowercase());
        } else if let Some(rest) = line.strip_prefix("ID_LIKE=") {
            id_like = Some(unquote(rest).to_ascii_lowercase());
        }
    }
    let norm = |s: &str| -> Option<String> {
        if s.starts_with("opensuse") {
            return Some("opensuse".into());
        }
        KNOWN.iter().find(|k| **k == s).map(|k| k.to_string())
    };
    if let Some(found) = id.as_deref().and_then(norm) {
        return Some(found);
    }
    // ID_LIKE: daha özel olan önce (ubuntu > debian).
    let like = id_like.unwrap_or_default();
    let tokens: Vec<&str> = like.split_whitespace().collect();
    for pref in ["arch", "ubuntu", "debian", "fedora", "opensuse", "suse"] {
        if tokens.iter().any(|t| *t == pref || t.starts_with(pref)) {
            return Some(if pref == "suse" { "opensuse" } else { pref }.to_string());
        }
    }
    None
}

fn unquote(value: &str) -> String {
    let v = value.trim();
    if v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
    {
        v[1..v.len() - 1].to_string()
    } else {
        v.to_string()
    }
}

/// Gerçek host: macOS → `macos`, Linux → `os-release` eşlemesi.
pub fn detect_host_distro() -> Option<String> {
    if cfg!(target_os = "macos") {
        return Some("macos".into());
    }
    if !cfg!(target_os = "linux") {
        return None;
    }
    let text = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .ok()?;
    distro_from_os_release(&text)
}

/// Paket yöneticisi + paket adından kurulum komutu (bilinmeyen PM → `None`).
pub fn install_command(manager: &str, package: &str) -> Option<String> {
    let p = package.trim();
    if p.is_empty() || p.contains(char::is_whitespace) {
        return None;
    }
    let cmd = match manager {
        "pacman" => format!("sudo pacman -S {p}"),
        "apt" | "apt-get" => format!("sudo apt install {p}"),
        "dnf" | "dnf5" => format!("sudo dnf install {p}"),
        "zypper" => format!("sudo zypper install {p}"),
        "apk" => format!("sudo apk add {p}"),
        "xbps" | "xbps-install" => format!("sudo xbps-install {p}"),
        "emerge" => format!("sudo emerge --ask {p}"),
        "nix" => format!("nix-shell -p {p}"),
        "brew" => format!("brew install {p}"),
        _ => return None,
    };
    Some(cmd)
}

/// Komut için host dağıtımına uyan kurulum satırı.
///
/// `distro` = `detect_host_distro()` çıktısı. macOS’ta `brew` referansı
/// dağıtım listesinden bağımsız kabul edilir.
pub fn install_line_for(cmd: &CommandEntry, distro: &str) -> Option<String> {
    let d = distro.to_ascii_lowercase();
    cmd.package_refs
        .iter()
        .filter(|r| {
            if d == "macos" {
                r.manager == "brew"
            } else {
                r.distributions.iter().any(|x| x.eq_ignore_ascii_case(&d))
            }
        })
        .find_map(|r| install_command(&r.manager, &r.package))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_release_maps_ids_and_likes() {
        assert_eq!(distro_from_os_release("ID=arch\n").as_deref(), Some("arch"));
        assert_eq!(
            distro_from_os_release("ID=endeavouros\nID_LIKE=\"arch\"\n").as_deref(),
            Some("arch")
        );
        assert_eq!(
            distro_from_os_release("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n").as_deref(),
            Some("ubuntu")
        );
        assert_eq!(
            distro_from_os_release("ID=nixos\n").as_deref(),
            Some("nixos")
        );
        assert_eq!(
            distro_from_os_release("ID=\"opensuse-tumbleweed\"\n").as_deref(),
            Some("opensuse")
        );
        assert_eq!(distro_from_os_release("ID=unknownos\n"), None);
    }

    fn entry(refs: &[(&str, &str, &[&str])]) -> CommandEntry {
        let refs: Vec<serde_json::Value> = refs
            .iter()
            .map(|(m, p, d)| serde_json::json!({"manager": m, "package": p, "distributions": d}))
            .collect();
        serde_json::from_value(serde_json::json!({
            "id": "strace",
            "name": "strace",
            "platforms": ["linux"],
            "risk": "caution",
            "package_refs": refs,
        }))
        .expect("CommandEntry")
    }

    #[test]
    fn picks_only_the_host_distro_line() {
        let e = entry(&[
            ("pacman", "strace", &["arch"]),
            ("apt", "strace", &["debian", "ubuntu"]),
            ("nix", "strace", &["nixos"]),
        ]);
        assert_eq!(
            install_line_for(&e, "arch").as_deref(),
            Some("sudo pacman -S strace")
        );
        assert_eq!(
            install_line_for(&e, "ubuntu").as_deref(),
            Some("sudo apt install strace")
        );
        assert_eq!(
            install_line_for(&e, "nixos").as_deref(),
            Some("nix-shell -p strace")
        );
        assert_eq!(
            install_line_for(&e, "fedora"),
            None,
            "başka dağıtımın satırı önerilmez"
        );
    }
}
