//! Kullanıcının kabuğu, ayar dosyası ve Nova'nın oradaki bölümü.

use super::{Eyes, Seen, Text};
use crate::content::settings;
use crate::machine::Family;
use crate::settings::section::inside;

/// Belgeler klasörü ve Windows PowerShell'in betiklere izni. Klasörün adı
/// Türkçe olabilir; konsolun kod sayfası onu bozardı.
const ASK_WINDOWS: &str = "[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false; [Environment]::GetFolderPath('MyDocuments'); Get-ExecutionPolicy";

/// Ayarı bilinen bir kabuk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shell {
    /// Açılırken okuduğu dosya.
    pub file: String,
    /// Nova'nın yazacağı satırlar.
    pub lines: &'static [String],
    pub wrote: Wrote,
}

/// Nova'nın dosyadaki bölümü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrote {
    Nothing,
    /// Eski bir Nova'nın yazdığı ya da elle değişmiş.
    Older,
    Same,
}

impl Seen {
    pub(super) fn see_shells(&mut self, eyes: &dyn Eyes, family: Family) {
        self.shells.clear();
        if family == Family::Windows {
            return self.see_powershells(eyes);
        }
        let set = |name: &str| eyes.env(name).filter(|value| !value.is_empty());
        let (Some(home), Some(shell)) = (set("HOME"), set("SHELL")) else {
            return;
        };
        let (id, file) = match shell.rsplit('/').next() {
            Some("bash") if family == Family::Mac => ("bash", mac_bash(eyes, &home)),
            Some("bash") => ("bash", format!("{home}/.bashrc")),
            Some("zsh") => {
                let folder = set("ZDOTDIR").unwrap_or(home);
                ("zsh", format!("{folder}/.zshrc"))
            }
            Some("fish") => {
                let folder = set("XDG_CONFIG_HOME").unwrap_or(format!("{home}/.config"));
                ("fish", format!("{folder}/fish/config.fish"))
            }
            _ => return,
        };
        self.shells = vec![shell_at(eyes, id, file)];
    }

    fn see_powershells(&mut self, eyes: &dyn Eyes) {
        let answer = eyes.text(&["powershell", "-NoProfile", "-Command", ASK_WINDOWS]);
        let answer = answer.unwrap_or_default();
        let mut lines = answer.trim_start_matches('\u{feff}').lines().map(str::trim);
        let (Some(documents), Some(rule)) = (lines.next(), lines.next()) else {
            return;
        };
        // Klasörü bulunamayan hesapta boş gelir.
        if !documents.contains('\\') {
            return;
        }
        let file = |folder| format!(r"{documents}\{folder}\Microsoft.PowerShell_profile.ps1");
        // Yalnızca imzalı betiğe izin veren, Nova'nınkini açılışta hatayla geçer.
        if rule != "AllSigned" {
            self.no_scripts = rule == "Restricted";
            let old = shell_at(eyes, "powershell", file("WindowsPowerShell"));
            self.shells.push(old);
        }
        if eyes.has("pwsh") {
            let new = shell_at(eyes, "powershell", file("PowerShell"));
            self.shells.push(new);
        }
    }
}

/// Mac'te her terminal oturum açar; bash bunlardan ilk bulduğunu okur.
fn mac_bash(eyes: &dyn Eyes, home: &str) -> String {
    let files = [".bash_profile", ".bash_login", ".profile"];
    let mut files = files.map(|name| format!("{home}/{name}")).into_iter();
    let first = files.clone().next().unwrap_or_default();
    files
        .find(|path| eyes.changed(path).is_some())
        .unwrap_or(first)
}

fn shell_at(eyes: &dyn Eyes, id: &str, file: String) -> Shell {
    let lines = settings().shell(id);
    let text = eyes.read(&file).unwrap_or_default();
    let wrote = match inside(&text) {
        None => Wrote::Nothing,
        Some(own) if own == lines => Wrote::Same,
        Some(_) => Wrote::Older,
    };
    Shell { file, lines, wrote }
}

#[cfg(test)]
mod tests {
    use super::super::super::eyes::fake::Fake;
    use super::*;

    fn seen(eyes: &Fake, family: Family) -> Seen {
        let mut seen = Seen::default();
        seen.see_shells(eyes, family);
        seen
    }

    fn files(eyes: &Fake, family: Family) -> Vec<String> {
        let shells = seen(eyes, family).shells;
        shells.into_iter().map(|shell| shell.file).collect()
    }

    fn unix(shell: &'static str) -> Fake {
        Fake {
            env: vec![("HOME", "/home/ayse"), ("SHELL", shell)],
            ..Fake::default()
        }
    }

    #[test]
    fn each_shell_reads_its_own_file() {
        assert_eq!(
            files(&unix("/bin/bash"), Family::Apt),
            ["/home/ayse/.bashrc"]
        );
        assert_eq!(
            files(&unix("/usr/bin/zsh"), Family::Dnf),
            ["/home/ayse/.zshrc"]
        );
        let termux = "/data/data/com.termux/files/usr/bin/bash";
        assert_eq!(files(&unix(termux), Family::Termux), ["/home/ayse/.bashrc"]);
        let mut fish = unix("/usr/bin/fish");
        let file = "/home/ayse/.config/fish/config.fish";
        assert_eq!(files(&fish, Family::Apt), [file]);
        fish.env.push(("XDG_CONFIG_HOME", "/ayar"));
        assert_eq!(files(&fish, Family::Apt), ["/ayar/fish/config.fish"]);
        // Bilinmeyen kabuğa bir şey yazılmaz.
        for other in ["/bin/sh", "/usr/bin/nu", ""] {
            assert_eq!(files(&unix(other), Family::Apt), [""; 0], "{other}");
        }
        assert_eq!(files(&Fake::default(), Family::Apt), [""; 0]);
        let mut moved = unix("/bin/zsh");
        moved.env.push(("ZDOTDIR", "/home/ayse/.config/zsh"));
        assert_eq!(
            files(&moved, Family::Pacman),
            ["/home/ayse/.config/zsh/.zshrc"]
        );
        let bash = seen(&unix("/bin/bash"), Family::Apt).shells;
        let zsh = seen(&unix("/bin/zsh"), Family::Apt).shells;
        assert!(!bash[0].lines.is_empty() && bash[0].lines != zsh[0].lines);
    }

    /// Mac'te her terminal oturum açar; bash o zaman `.bashrc` okumaz.
    /// `.bash_profile` yazılsaydı var olan `.profile` artık okunmazdı.
    #[test]
    fn bash_on_a_mac_reads_the_first_profile_it_finds() {
        let mut eyes = unix("/bin/bash");
        assert_eq!(files(&eyes, Family::Mac), ["/home/ayse/.bash_profile"]);
        eyes.files.push(("/home/ayse/.profile", ""));
        assert_eq!(files(&eyes, Family::Mac), ["/home/ayse/.profile"]);
        eyes.files.push(("/home/ayse/.bash_profile", ""));
        assert_eq!(files(&eyes, Family::Mac), ["/home/ayse/.bash_profile"]);
        assert_eq!(files(&unix("/bin/zsh"), Family::Mac), ["/home/ayse/.zshrc"]);
    }

    #[test]
    fn what_nova_wrote_is_compared_with_what_it_would_write() {
        let wrote = |text: &str| {
            let mut eyes = unix("/bin/bash");
            eyes.files
                .push(("/home/ayse/.bashrc", text.to_string().leak()));
            seen(&eyes, Family::Apt).shells[0].wrote
        };
        let lines = settings().shell("bash").join("\n");
        assert_eq!(wrote("a\n"), Wrote::Nothing);
        let now = format!("a\n# >>> nova >>>\n{lines}\n# <<< nova <<<\n");
        assert_eq!(wrote(&now), Wrote::Same);
        assert_eq!(wrote("# >>> nova >>>\nx\n# <<< nova <<<\n"), Wrote::Older);
    }

    fn windows(answer: &'static str, programs: &'static [&'static str]) -> Fake {
        let ask = format!("powershell -NoProfile -Command {ASK_WINDOWS}");
        Fake {
            answers: vec![(ask.leak(), 0, answer)],
            programs,
            ..Fake::default()
        }
    }

    /// Windows'la gelen PowerShell ile sonradan kurulanın dosyaları ayrıdır.
    #[test]
    fn both_powershells_are_found() {
        const BOTH: &[&str] = &["powershell", "pwsh"];
        let old = r"C:\Users\Ayşe\Belgeler\WindowsPowerShell\Microsoft.PowerShell_profile.ps1";
        let new = r"C:\Users\Ayşe\Belgeler\PowerShell\Microsoft.PowerShell_profile.ps1";
        let answer = "\u{feff}C:\\Users\\Ayşe\\Belgeler\r\nRestricted\r\n";
        let fresh = seen(&windows(answer, &["powershell"]), Family::Windows);
        assert_eq!(fresh.shells.len(), 1);
        assert_eq!(fresh.shells[0].file, old);
        assert!(fresh.no_scripts);
        let answer = "C:\\Users\\Ayşe\\Belgeler\r\nRemoteSigned\r\n";
        let eyes = windows(answer, BOTH);
        assert_eq!(files(&eyes, Family::Windows), [old, new]);
        assert!(!seen(&eyes, Family::Windows).no_scripts);
        // Yalnızca imzalı betiğe izin veren, Nova'nınkini de çalıştırmaz.
        let answer = "C:\\Users\\Ayşe\\Belgeler\r\nAllSigned\r\n";
        assert_eq!(files(&windows(answer, BOTH), Family::Windows), [new]);
        for bad in ["", "\r\nRestricted\r\n", "Belgeler\r\nRestricted\r\n"] {
            assert_eq!(
                files(&windows(bad, BOTH), Family::Windows),
                [""; 0],
                "{bad}"
            );
        }
    }
}
