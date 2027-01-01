//! Kabuğun ayar dosyasında Nova'nın bölümü.
//!
//! Dosya kullanıcınındır: yalnızca iki işaretin arası yazılır ve silinir,
//! öbür satırlara dokunulmaz.

use crate::command_line::join;
use std::io;
use std::path::PathBuf;

pub const START: &str = "# >>> nova >>>";
pub const END: &str = "# <<< nova <<<";

/// Bölümün yazılacağı ya da silineceği dosya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub path: PathBuf,
    /// Yoksa bölüm silinir.
    pub lines: Vec<String>,
}

/// Dosyadaki bölümün işaretler arasındaki satırları.
pub fn inside(text: &str) -> Option<Vec<&str>> {
    let mut lines = text.lines().skip_while(|line| *line != START);
    lines.next()?;
    let lines: Vec<&str> = lines.collect();
    let end = lines.iter().position(|line| *line == END)?;
    Some(lines[..end].to_vec())
}

impl Section {
    /// Bölümü yeniler ya da siler. Dosya yerinde yazılır: bağ da sahibi de
    /// izinleri de aynı kalır.
    pub fn write(&self) -> io::Result<()> {
        let now = match std::fs::read(&self.path) {
            Ok(now) => Some(now),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        let new = self.renewed(now.as_deref().unwrap_or_default())?;
        if now.as_deref().unwrap_or_default() == new {
            return Ok(());
        }
        let Some(now) = now else {
            let folder = self.path.parent().ok_or(io::ErrorKind::InvalidInput)?;
            std::fs::create_dir_all(folder)?;
            return std::fs::write(&self.path, new);
        };
        // Disk dolarsa yarım kalan dosyanın yerine eskisi konur.
        let mut kept = self.path.clone().into_os_string();
        kept.push(".nova-yedek");
        let written = std::fs::write(&kept, &now).and_then(|()| std::fs::write(&self.path, new));
        match written {
            Ok(()) => {
                let _ = std::fs::remove_file(&kept);
            }
            Err(_) => {
                let _ = std::fs::write(&self.path, &now);
            }
        }
        written
    }

    /// Dosyanın yeni hâli. Harflerine bakılmaz: eski bir kod sayfasıyla
    /// yazılmış olabilir.
    fn renewed(&self, now: &[u8]) -> io::Result<Vec<u8>> {
        // Windows'un iki baytlık harfleriyle yazılmış dosyaya eklenen okunmaz.
        if now.contains(&0) || now.starts_with(b"\xff\xfe") || now.starts_with(b"\xfe\xff") {
            return Err(io::Error::other("UTF-16"));
        }
        let windows = now.windows(2).any(|pair| pair == b"\r\n");
        let end: &[u8] = if windows { b"\r\n" } else { b"\n" };
        let is = |line: &[u8], mark: &str| {
            let line = line.strip_suffix(b"\n").unwrap_or(line);
            line.strip_suffix(b"\r").unwrap_or(line) == mark.as_bytes()
        };
        let is_empty = |line: &&[u8]| is(line, "");
        let mut kept: Vec<&[u8]> = Vec::new();
        let mut skipping = false;
        for line in now.split_inclusive(|letter| *letter == b'\n') {
            if skipping {
                skipping = !is(line, END);
            } else if is(line, START) {
                skipping = true;
                // Üstündeki boş satırı da Nova koymuştu.
                kept.pop_if(|line| is_empty(&&**line));
            } else {
                kept.push(line);
            }
        }
        if skipping {
            return Err(io::Error::other(format!("\"{END}\"?")));
        }
        let mut text = kept.concat();
        if !text.is_empty() && !text.ends_with(b"\n") {
            text.extend(end);
        }
        if !self.lines.is_empty() {
            let gap = (!text.is_empty()).then_some("");
            for line in gap.into_iter().chain(self.marked()) {
                text.extend(line.as_bytes());
                text.extend(end);
            }
        }
        Ok(text)
    }

    fn marked(&self) -> impl Iterator<Item = &str> {
        let lines = self.lines.iter().map(String::as_str);
        [START].into_iter().chain(lines).chain([END])
    }

    /// Terminale yapıştırılınca bölümü ekleyen satırlar.
    pub fn pasted(&self) -> Vec<String> {
        if self.lines.is_empty() {
            return Vec::new();
        }
        let path = self.path.display().to_string();
        // Örnekteki `~` ve `$PROFILE` tırnak içinde açılmaz.
        let open = path.starts_with(['~', '$']);
        let powershell = path.ends_with(".ps1") || path.starts_with('$');
        // fish'in metin bloğu yoktur; tek tırnak satırları aşar.
        if path.ends_with(".fish") {
            let path = if open { path } else { join([path.as_str()]) };
            let quoted = |line: &str| line.replace('\\', "\\\\").replace('\'', "\\'");
            let mut lines = vec![format!("mkdir -p (dirname {path})"), "echo '".to_string()];
            lines.extend(self.marked().map(quoted));
            if let Some(end) = lines.last_mut() {
                end.push_str(&format!("' >> {path}"));
            }
            return lines;
        }
        let (first, last) = if powershell {
            let path = match open {
                true => path,
                false => format!("'{}'", path.replace('\'', "''")),
            };
            let folder = "New-Item -ItemType Directory -Force";
            let folder = format!("{folder} (Split-Path {path}) | Out-Null");
            (vec![folder, format!("Add-Content {path} @'")], "'@")
        } else {
            let path = if open { path } else { join([path.as_str()]) };
            (vec![format!("cat >> {path} <<'EOF'")], "EOF")
        };
        let lines = [""].into_iter().chain(self.marked()).chain([last]);
        first.into_iter().chain(lines.map(str::to_string)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn section(path: &Path, lines: &[&str]) -> Section {
        Section {
            path: path.into(),
            lines: lines.iter().map(|line| line.to_string()).collect(),
        }
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nova-section-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// `before` dosyasına bölüm yazılır, sonra silinir.
    fn both(before: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let dir = folder("iki");
        let path = dir.join("rc");
        std::fs::write(&path, before).unwrap();
        section(&path, &["alias ll='ls'", "b"]).write().unwrap();
        let written = std::fs::read(&path).unwrap();
        section(&path, &[]).write().unwrap();
        let removed = std::fs::read(&path).unwrap();
        let left = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(left, 1, "yedeği kalmaz");
        std::fs::remove_dir_all(dir).unwrap();
        (written, removed)
    }

    #[test]
    fn the_section_goes_to_the_end_and_leaves_no_trace() {
        let (written, removed) = both(b"a=1\n");
        let wanted = "a=1\n\n# >>> nova >>>\nalias ll='ls'\nb\n# <<< nova <<<\n";
        assert_eq!(String::from_utf8(written).unwrap(), wanted);
        assert_eq!(removed, b"a=1\n");
        // Windows'ta satırlar iki harfle biter.
        let (written, removed) = both(b"a=1\r\n");
        let wanted = "a=1\r\n\r\n# >>> nova >>>\r\nalias ll='ls'\r\nb\r\n# <<< nova <<<\r\n";
        assert_eq!(String::from_utf8(written).unwrap(), wanted);
        assert_eq!(removed, b"a=1\r\n");
        assert_eq!(both(b"").1, b"");
        // Son satırı yarım bırakılmış dosya.
        assert_eq!(both(b"a=1").1, b"a=1\n");
    }

    /// Eski kod sayfasıyla yazılmış profilin harfleri bozulmaz.
    #[test]
    fn letters_it_cannot_read_stay_as_they_are() {
        let (written, removed) = both(b"# \xfeark\xfd\n");
        assert!(written.starts_with(b"# \xfeark\xfd\n\n# >>> nova"));
        assert_eq!(removed, b"# \xfeark\xfd\n");
    }

    #[test]
    fn an_old_section_is_renewed_and_the_rest_stays() {
        let dir = folder("yeni");
        let path = dir.join("rc");
        let old = "a\n\n# >>> nova >>>\neski\n# <<< nova <<<\n\nb\n";
        std::fs::write(&path, old).unwrap();
        section(&path, &["yeni"]).write().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, "a\n\nb\n\n# >>> nova >>>\nyeni\n# <<< nova <<<\n");
        assert_eq!(inside(&text), Some(vec!["yeni"]));
        section(&path, &["yeni"]).write().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        // Elle iki kez yapıştırılmış.
        std::fs::write(&path, format!("{text}{text}")).unwrap();
        section(&path, &[]).write().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, "a\n\nb\na\n\nb\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Nerede bittiği bilinmeyen bölüm silinseydi kullanıcının satırları da
    /// giderdi.
    #[test]
    fn a_section_without_an_end_is_not_touched() {
        let dir = folder("yarim");
        let path = dir.join("rc");
        for text in [
            "a\n# >>> nova >>>\nb\nc\n".as_bytes(),
            b"\xff\xfea\x00\n\x00",
        ] {
            std::fs::write(&path, text).unwrap();
            assert!(section(&path, &["x"]).write().is_err());
            assert!(section(&path, &[]).write().is_err());
            assert_eq!(std::fs::read(&path).unwrap(), text);
        }
        assert_eq!(inside("a\n# >>> nova >>>\nb\n"), None);
        assert_eq!(inside("a\n"), None);
        assert_eq!(
            inside("# >>> nova >>>\r\nb\r\n# <<< nova <<<\r\n"),
            Some(vec!["b"])
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_file_is_made_only_to_write() {
        let dir = folder("yok");
        let path = dir.join("PowerShell/profile.ps1");
        section(&path, &[]).write().unwrap();
        assert!(!path.exists() && !dir.join("PowerShell").exists());
        section(&path, &["x"]).write().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, "# >>> nova >>>\nx\n# <<< nova <<<\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Ayarlarını bir depoda tutanın dosyası oraya bağdır; bağ kalmalıdır.
    #[cfg(unix)]
    #[test]
    fn a_linked_file_stays_a_link_and_keeps_its_rights() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let dir = folder("bag");
        let (real, link) = (dir.join("depo-bashrc"), dir.join(".bashrc"));
        std::fs::write(&real, "a\n").unwrap();
        std::fs::set_permissions(&real, PermissionsExt::from_mode(0o600)).unwrap();
        symlink(&real, &link).unwrap();
        section(&link, &["x"]).write().unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert!(std::fs::read_to_string(&real).unwrap().contains("\nx\n"));
        let mode = std::fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn it_can_be_pasted_by_hand() {
        let pasted = |path: &str, lines| section(Path::new(path), lines).pasted();
        assert_eq!(
            pasted("/home/a b/.bashrc", &["x"]),
            [
                "cat >> '/home/a b/.bashrc' <<'EOF'",
                "",
                "# >>> nova >>>",
                "x",
                "# <<< nova <<<",
                "EOF"
            ]
        );
        assert_eq!(
            pasted("/home/a/.config/fish/config.fish", &["a '\\n'"]),
            [
                "mkdir -p (dirname /home/a/.config/fish/config.fish)",
                "echo '",
                "# >>> nova >>>",
                "a \\'\\\\n\\'",
                "# <<< nova <<<' >> /home/a/.config/fish/config.fish",
            ]
        );
        // Örnekteki yeri kabuğun kendisi bulur.
        assert_eq!(pasted("~/.bashrc", &["x"])[0], "cat >> ~/.bashrc <<'EOF'");
        assert_eq!(
            pasted("$PROFILE", &["x"]),
            [
                "New-Item -ItemType Directory -Force (Split-Path $PROFILE) | Out-Null",
                "Add-Content $PROFILE @'",
                "",
                "# >>> nova >>>",
                "x",
                "# <<< nova <<<",
                "'@"
            ]
        );
        assert_eq!(
            pasted(r"C:\Users\ay'se\p.ps1", &["x"])[1],
            r"Add-Content 'C:\Users\ay''se\p.ps1' @'"
        );
        assert_eq!(pasted("~/.bashrc", &[]), [""; 0]);
    }
}
