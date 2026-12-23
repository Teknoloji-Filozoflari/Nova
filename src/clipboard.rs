//! Panoya kopyalama.
//!
//! Bu bilgisayarda panonun kendi programı kullanılır (`wl-copy`, `xclip`,
//! `pbcopy`, `clip`…). SSH ile bağlanılan sunucuda böyle bir program yoktur;
//! yazı OSC 52 dizisiyle kullanıcının terminaline gönderilir, panoya terminal
//! koyar. Terminal cevap vermediği için o durumda "kopyalandı" denmez.

/// Kopyalamanın sonucu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Copied {
    /// Pano programı yazıyı aldı.
    Sure,
    /// Terminale gönderildi; alıp almadığı bilinmez.
    Sent,
}

/// Oturumun panoyla ilgili işaretleri.
#[derive(Debug, Clone, Copy, Default)]
struct Session {
    ssh: bool,
    tmux: bool,
    wayland: bool,
    x11: bool,
    wsl: bool,
    termux: bool,
}

/// Program ve argümanları; son bilgi başarılı olursa söylenecek sonuç.
type Program = (&'static [&'static str], Copied);

/// Yazıyı panoya koyar.
pub fn copy(text: &str) -> Copied {
    for (argv, copied) in programs(std::env::consts::OS, Session::read()) {
        if feed(argv, text) {
            return copied;
        }
    }
    let _ = crate::terminal_guard::write_sequence(&osc52(text));
    Copied::Sent
}

/// Terminalin panosuna yazan OSC 52 dizisi.
pub fn osc52(text: &str) -> String {
    use base64::prelude::{Engine, BASE64_STANDARD};
    format!("\x1b]52;c;{}\x07", BASE64_STANDARD.encode(text))
}

/// Bu oturumda denenecek programlar, sırayla.
fn programs(os: &str, session: Session) -> Vec<Program> {
    let mut list: Vec<Program> = Vec::new();
    // SSH'de sunucunun panosu, kullanıcının önündeki pano değildir.
    if !session.ssh {
        if session.termux {
            list.push((&["termux-clipboard-set"], Copied::Sure));
        } else if os == "windows" || session.wsl {
            list.push((&["clip.exe"], Copied::Sure));
        } else if os == "macos" {
            list.push((&["pbcopy"], Copied::Sure));
        }
        if session.wayland {
            list.push((&["wl-copy"], Copied::Sure));
        }
        if session.x11 {
            list.push((&["xclip", "-selection", "clipboard"], Copied::Sure));
            list.push((&["xsel", "--input", "--clipboard"], Copied::Sure));
        }
    }
    // tmux, içindeki uygulamanın OSC 52 dizisini varsayılan ayarda yok sayar.
    // `-w` (3.2 ve sonrası) dıştaki terminalin panosuna da gönderir.
    if session.tmux {
        list.push((&["tmux", "load-buffer", "-w", "-"], Copied::Sent));
        list.push((&["tmux", "load-buffer", "-"], Copied::Sent));
    }
    list
}

/// Programı çalıştırıp yazıyı girdisine verir.
fn feed(argv: &[&str], text: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let Ok(program) = which::which(argv[0]) else {
        return false;
    };
    let child = Command::new(program)
        .args(&argv[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    // `clip` yazıyı konsolun kod sayfasında okur; Türkçe harf ancak UTF-16
    // olarak bozulmadan geçer.
    let bytes = if argv[0] == "clip.exe" && !text.is_ascii() {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    } else {
        text.as_bytes().to_vec()
    };
    let written = child
        .stdin
        .take()
        .is_some_and(|mut input| input.write_all(&bytes).is_ok());
    child.wait().is_ok_and(|status| status.success()) && written
}

impl Session {
    fn read() -> Self {
        let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        Self {
            ssh: set("SSH_CONNECTION") || set("SSH_TTY"),
            tmux: set("TMUX"),
            wayland: set("WAYLAND_DISPLAY"),
            x11: set("DISPLAY"),
            wsl: set("WSL_DISTRO_NAME"),
            termux: set("TERMUX_VERSION"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(os: &str, session: Session) -> Vec<&'static str> {
        programs(os, session)
            .into_iter()
            .map(|(argv, _)| argv[0])
            .collect()
    }

    #[test]
    fn the_terminal_sequence_is_base64() {
        assert_eq!(osc52("ls"), "\x1b]52;c;bHM=\x07");
        assert_eq!(osc52("ş"), "\x1b]52;c;xZ8=\x07");
        assert_eq!(osc52(""), "\x1b]52;c;\x07");
    }

    #[test]
    fn a_desktop_uses_its_own_program() {
        let wayland = Session {
            wayland: true,
            x11: true,
            ..Session::default()
        };
        assert_eq!(names("linux", wayland), ["wl-copy", "xclip", "xsel"]);
        assert_eq!(names("macos", Session::default()), ["pbcopy"]);
        assert_eq!(names("windows", Session::default()), ["clip.exe"]);
        let wsl = Session {
            wsl: true,
            ..Session::default()
        };
        assert_eq!(names("linux", wsl), ["clip.exe"]);
        let termux = Session {
            termux: true,
            ..Session::default()
        };
        assert_eq!(names("android", termux), ["termux-clipboard-set"]);
    }

    #[test]
    fn over_ssh_only_the_terminal_can_copy() {
        // Sunucudaki X panosu kullanıcının bilgisayarındaki pano değildir.
        let session = Session {
            ssh: true,
            x11: true,
            ..Session::default()
        };
        assert!(names("linux", session).is_empty());
        assert!(names("linux", Session::default()).is_empty());
    }

    #[test]
    fn tmux_hides_the_sequence_so_it_is_asked_itself() {
        let session = Session {
            ssh: true,
            tmux: true,
            ..Session::default()
        };
        let programs = programs("linux", session);
        assert_eq!(programs[0].0, ["tmux", "load-buffer", "-w", "-"]);
        assert!(programs.iter().all(|(_, copied)| *copied == Copied::Sent));
    }
}
