//! Sistem tarayıcısında HTTPS URL açma.
//!
//! Platforma göre açıcı: Linux `xdg-open`, Android `termux-open-url`, macOS `open`, Windows
//! `rundll32 url.dll,FileProtocolHandler`. Kabuk kullanılmaz (`cmd /C start`
//! gibi): URL içindeki `&` bölünmez; program ve URL ayrı argümandır.
//! Nova yalnızca sürecin başlatıldığını doğrular.

use std::process::{Command, Stdio};

/// Bu platformda URL açacak program ve argümanları (URL en sonda).
pub fn opener_command(url: &str) -> (&'static str, Vec<String>) {
    if cfg!(windows) {
        (
            "rundll32",
            vec!["url.dll,FileProtocolHandler".into(), url.into()],
        )
    } else if cfg!(target_os = "macos") {
        ("open", vec![url.into()])
    } else if cfg!(target_os = "android") {
        ("termux-open-url", vec![url.into()])
    } else {
        ("xdg-open", vec![url.into()])
    }
}

/// `url` adresini varsayılan tarayıcıda açmayı dener.
///
/// Yalnızca `https://` kabul edilir (Nova'nın ağ güven sınırıyla uyumlu).
pub fn open_https_url(url: &str) -> Result<(), String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("açılacak adres boş".into());
    }
    if !url.starts_with("https://") {
        return Err(format!(
            "yalnızca https:// adresleri açılır (verilen: {})",
            truncate_for_err(url, 48)
        ));
    }
    let (program, args) = opener_command(url);
    Command::new(crate::process::resolve_program(program))
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("tarayıcı açılamadı ({program}): {e}"))?;
    Ok(())
}

/// `owner/repo` veya tam HTTPS GitHub adresini tarayıcı URL'sine çevirir.
pub fn github_repo_https_url(repo: &str) -> Option<String> {
    let repo = repo.trim();
    if repo.is_empty() {
        return None;
    }
    if repo.starts_with("https://") {
        return Some(repo.to_string());
    }
    if repo.starts_with("http://") {
        return None;
    }
    // "owner/repo" kısa biçimi
    if repo.contains('/') && !repo.contains(' ') {
        return Some(format!("https://github.com/{repo}"));
    }
    None
}

fn truncate_for_err(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let kept: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{kept}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_https() {
        assert!(open_https_url("http://example.com").is_err());
        assert!(open_https_url("ftp://example.com").is_err());
        assert!(open_https_url("").is_err());
    }

    #[test]
    fn opener_keeps_url_as_one_last_argument() {
        let url = "https://example.com/a?x=1&y=2";
        let (program, args) = opener_command(url);
        assert_eq!(args.last().map(String::as_str), Some(url));
        if cfg!(windows) {
            assert_eq!(program, "rundll32");
            assert_eq!(args[0], "url.dll,FileProtocolHandler");
        } else if cfg!(target_os = "macos") {
            assert_eq!(program, "open");
        } else if cfg!(target_os = "android") {
            assert_eq!(program, "termux-open-url");
        } else {
            assert_eq!(program, "xdg-open");
        }
    }

    #[test]
    fn github_short_form_becomes_https() {
        assert_eq!(
            github_repo_https_url("jesseduffield/lazygit").as_deref(),
            Some("https://github.com/jesseduffield/lazygit")
        );
        assert_eq!(
            github_repo_https_url("https://github.com/a/b").as_deref(),
            Some("https://github.com/a/b")
        );
        assert!(github_repo_https_url("http://evil.example").is_none());
    }
}
