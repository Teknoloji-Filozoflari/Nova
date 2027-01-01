//! Ayarların yazdığı dosyalar: sistemin ayar dosyaları ve SSH anahtarları.

use crate::command_line::join;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(unix)]
use std::io::Read;

/// Sistemin klasörüne konacak dosya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootFile {
    pub path: String,
    pub lines: Vec<String>,
    /// Dosyanın bütünü değil, yalnızca bu sözcükle başlayan satırı değişir.
    pub swap: Option<String>,
    /// Nova yönetici değilse dosyayı yerine `sudo` koyar.
    pub sudo: bool,
    /// Yalnızca root okur; eskisi yanında saklanmaz.
    pub private: bool,
}

impl RootFile {
    /// Dosyanın izinleri. `sudo` kurallarını başkası okuyamamalıdır; `visudo`
    /// başka izinle duranı hatalı sayar.
    fn mode(&self) -> &'static str {
        match self.private {
            true => "600",
            false if self.path.starts_with("/etc/sudoers.d/") => "440",
            false => "644",
        }
    }

    /// Yazıldığında dosyanın bütünü. `now` şimdiki hâlidir.
    fn text(&self, now: Option<&str>) -> String {
        let mut lines = self.lines.join("\n");
        lines.push('\n');
        let (Some(word), Some(now)) = (&self.swap, now) else {
            return lines;
        };
        let mut text = String::new();
        let mut swapped = false;
        for line in now.lines() {
            if line.split_whitespace().next() != Some(word) {
                text.push_str(line);
                text.push('\n');
            } else if !swapped {
                swapped = true;
                text.push_str(&lines);
            }
        }
        if !swapped {
            text.push_str(&lines);
        }
        text
    }

    /// Terminale yapıştırılınca aynı işi yapan satırlar. `new_folder`,
    /// dosyanın klasörü daha yoksa.
    pub fn pasted(&self, new_folder: bool) -> Vec<String> {
        let sudo = self.sudo.then_some("sudo");
        let command = |words: &[&str]| join(sudo.into_iter().chain(words.iter().copied()));
        if let Some(word) = &self.swap {
            // Yenisi en sona eklenir, eskisi silinir.
            let new = self.lines.iter().map(|line| format!("$a {line}"));
            let old = format!("/^{}[[:space:]]/d", word.replace('.', "\\."));
            let changes: Vec<String> = new.chain([old]).collect();
            let mut words = vec!["sed", "-i"];
            words.extend(changes.iter().flat_map(|change| ["-e", change]));
            words.push(&self.path);
            return vec![command(&words)];
        }
        let mut lines = Vec::new();
        if let Some((folder, _)) = self.path.rsplit_once('/').filter(|_| new_folder) {
            lines.push(command(&["mkdir", "-p", folder]));
        }
        if self.private {
            // İçi yazılmadan önce kimsenin okuyamadığı boş dosya.
            let empty = ["install", "-D", "-m", "600", "/dev/null", &self.path];
            lines.push(command(&empty));
        }
        lines.push(format!(
            "{} >/dev/null <<'EOF'",
            command(&["tee", &self.path])
        ));
        lines.extend(self.lines.iter().cloned());
        lines.push("EOF".into());
        if self.mode() == "440" {
            lines.push(command(&["chmod", "440", &self.path]));
        }
        lines
    }

    /// Dosyayı yerine koyacak komut. Şimdiden böyleyse yoktur.
    pub fn prepare(&self) -> io::Result<Option<Ready>> {
        let now = match std::fs::read_to_string(&self.path) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            // Fedora'da SSH'ın klasörünü yalnızca root okur.
            Err(_) if self.swap.is_none() => None,
            Err(error) => return Err(error),
        };
        let text = self.text(now.as_deref());
        if now.as_deref() == Some(text.as_str()) {
            return Ok(None);
        }
        let temporary = temporary(&text)?;
        let words: &[&str] = match self.private {
            true => &["install", "-D", "-m", self.mode()],
            false => &["install", "--backup=numbered", "-D", "-m", self.mode()],
        };
        let sudo = self.sudo.then_some("sudo");
        let mut argv: Vec<String> = sudo
            .iter()
            .chain(words)
            .map(|word| (*word).into())
            .collect();
        argv.push(temporary.display().to_string());
        argv.push(self.path.clone());
        Ok(Some(Ready { argv, temporary }))
    }
}

/// Yalnızca sahibinin okuyabildiği yeni bir geçici dosya.
fn temporary(text: &str) -> io::Result<PathBuf> {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = format!("nova-{}-{count}.conf", std::process::id());
    let path = std::env::temp_dir().join(name);
    let mut options = std::fs::File::options();
    // Dosya zaten varsa açılmaz: başkasının koyduğu bir bağa yazılmaz.
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&path)?.write_all(text.as_bytes());
    if written.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    written.map(|()| path)
}

/// Yerine konmaya hazır dosya; bırakılınca geçici kopyası silinir.
pub struct Ready {
    pub argv: Vec<String>,
    temporary: PathBuf,
}

impl Drop for Ready {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.temporary);
    }
}

/// Bir hesabın SSH ile girebileceği anahtarlar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyFile {
    /// Hesabın klasörü.
    pub home: PathBuf,
    pub keys: Vec<String>,
}

impl KeyFile {
    /// Eksik olanları ekler, kaç tane eklediğini söyler. Var olan satırlara
    /// dokunmaz.
    ///
    /// Nova root iken klasör başka birinindir ve ona güvenilmez: içindeki bağ
    /// izlenmez, yazılan dosya sahibine verilir.
    #[cfg(unix)]
    pub fn add(&self) -> io::Result<usize> {
        use rustix::fs::{fchmod, fchown, fstat, mkdirat, open, openat, Mode, OFlags};
        let folder = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let home = open(&self.home, folder, Mode::empty())?;
        let owner = fstat(&home)?;
        let (uid, gid) = (
            Some(rustix::fs::Uid::from_raw(owner.st_uid)),
            Some(rustix::fs::Gid::from_raw(owner.st_gid)),
        );
        let private = Mode::RWXU;
        match mkdirat(&home, ".ssh", private) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => {}
            Err(error) => return Err(error.into()),
        }
        let dir = openat(&home, ".ssh", folder, Mode::empty())?;
        let write =
            OFlags::RDWR | OFlags::APPEND | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let own = Mode::RUSR | Mode::WUSR;
        let file = openat(&dir, "authorized_keys", write, own)?;
        for (place, mode) in [(&dir, private), (&file, own)] {
            // Sahibi değişecekse Nova root'tur; başkası bunu yapamaz.
            let now = fstat(place)?;
            if (now.st_uid, now.st_gid) != (owner.st_uid, owner.st_gid) {
                fchown(place, uid, gid)?;
            }
            fchmod(place, mode)?;
        }
        let mut file = std::fs::File::from(file);
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        let missing = self.missing(&text);
        if !missing.is_empty() {
            let gap = if text.is_empty() || text.ends_with('\n') {
                ""
            } else {
                "\n"
            };
            file.write_all(format!("{gap}{}\n", missing.join("\n")).as_bytes())?;
        }
        Ok(missing.len())
    }

    #[cfg(not(unix))]
    pub fn add(&self) -> io::Result<usize> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Dosyada bulunmayanlar. Anahtarın yanındaki ad önemli değildir.
    #[cfg(unix)]
    fn missing(&self, text: &str) -> Vec<&str> {
        let body = |line: &str| {
            let mut words = line.split_whitespace();
            words
                .find(|word| word.starts_with("AAAA"))
                .map(str::to_string)
        };
        let known: Vec<String> = text.lines().filter_map(body).collect();
        let is_new = |key: &&str| body(key).is_none_or(|body| !known.contains(&body));
        self.keys
            .iter()
            .map(String::as_str)
            .filter(is_new)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, lines: &[&str]) -> RootFile {
        RootFile {
            path: path.into(),
            lines: lines.iter().map(|line| line.to_string()).collect(),
            swap: None,
            sudo: false,
            private: false,
        }
    }

    #[cfg(unix)]
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_whole_file_is_its_lines() {
        let file = file("/etc/x", &["a no", "b yes"]);
        assert_eq!(file.text(None), "a no\nb yes\n");
        assert_eq!(file.text(Some("eski\n")), "a no\nb yes\n");
    }

    #[test]
    fn only_the_named_line_is_swapped() {
        let mut file = file("/etc/hosts", &["127.0.1.1 yeni"]);
        file.swap = Some("127.0.1.1".into());
        let swapped = |now| file.text(Some(now));
        assert_eq!(
            swapped("127.0.0.1 localhost\n127.0.1.1 eski.ev eski\n127.0.1.10 komşu\n"),
            "127.0.0.1 localhost\n127.0.1.1 yeni\n127.0.1.10 komşu\n"
        );
        assert_eq!(
            swapped("127.0.1.1\teski\n# yorum\n127.0.1.1 öbürü"),
            "127.0.1.1 yeni\n# yorum\n"
        );
        assert_eq!(
            swapped("127.0.0.1 localhost"),
            "127.0.0.1 localhost\n127.0.1.1 yeni\n"
        );
        assert_eq!(file.text(None), "127.0.1.1 yeni\n");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_is_put_in_place_and_the_old_one_is_kept() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = folder("yer");
        let path = dir.join("conf.d/00-nova.conf");
        let put = |lines: &[&str]| {
            let ready = file(path.to_str().unwrap(), lines).prepare().unwrap()?;
            let (program, args) = ready.argv.split_first().unwrap();
            assert_eq!(program, "install", "root iken sudo yazılmaz");
            assert_eq!(ready.argv.last().map(String::as_str), path.to_str());
            let copy = std::fs::metadata(&ready.temporary).unwrap();
            assert_eq!(copy.permissions().mode() & 0o777, 0o600);
            let status = std::process::Command::new(program).args(args).status();
            assert!(status.unwrap().success());
            let temporary = ready.temporary.clone();
            drop(ready);
            assert!(!temporary.exists(), "geçici kopya kalmaz");
            Some(())
        };
        assert_eq!(put(&["a no"]), Some(()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a no\n");
        assert_eq!(std::fs::metadata(&path).unwrap().mode() & 0o777, 0o644);
        assert_eq!(put(&["a no"]), None, "aynı dosya yeniden yazılmaz");
        assert_eq!(put(&["a yes"]), Some(()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a yes\n");
        let kept = dir.join("conf.d/00-nova.conf.~1~");
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "a no\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Parola ve anahtar taşıyan dosya hiçbir an başkasınca okunmaz.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_secret_is_only_for_its_owner_and_leaves_no_copy() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder("gizli");
        let path = dir.join("nova/away.env");
        for text in ["a=1", "a=2"] {
            let mut file = file(path.to_str().unwrap(), &[text]);
            file.private = true;
            let ready = file.prepare().unwrap().unwrap();
            let (program, args) = ready.argv.split_first().unwrap();
            let status = std::process::Command::new(program).args(args).status();
            assert!(status.unwrap().success());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("{text}\n"));
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let names = std::fs::read_dir(dir.join("nova")).unwrap();
        assert_eq!(names.count(), 1, "eskisi yanında kalmaz");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_rule_for_sudo_is_not_for_everyone_to_read() {
        let file = file("/etc/sudoers.d/nova-boyle-bir-kural-yok", &["a"]);
        let ready = file.prepare().unwrap().unwrap();
        assert!(ready.argv.join(" ").contains(" -m 440 "));
        let pasted = file.pasted(false);
        assert_eq!(
            pasted.last().unwrap(),
            "chmod 440 /etc/sudoers.d/nova-boyle-bir-kural-yok"
        );
    }

    #[test]
    fn sudo_puts_the_file_when_nova_is_not_root() {
        let mut file = file("/nova-boyle-bir-klasor-yok/x.conf", &["a"]);
        file.sudo = true;
        let ready = file.prepare().unwrap().unwrap();
        assert_eq!(ready.argv[..2], ["sudo", "install"]);
        assert!(ready.argv.contains(&"--backup=numbered".to_string()));
    }

    /// Okunamayan dosyanın tek satırı değişemez: gerisi silinirdi.
    #[cfg(unix)]
    #[test]
    fn a_line_is_not_swapped_in_the_dark() {
        let dir = std::env::temp_dir();
        let mut file = file(dir.to_str().unwrap(), &["127.0.1.1 ad"]);
        file.swap = Some("127.0.1.1".into());
        assert!(file.prepare().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn keys_are_added_once_and_only_the_owner_reads_them() {
        use std::os::unix::fs::PermissionsExt;
        let home = folder("anahtar");
        let add = |keys: &[&str]| {
            let keys = keys.iter().map(|key| key.to_string()).collect();
            let home = home.clone();
            KeyFile { home, keys }.add().unwrap()
        };
        let path = home.join(".ssh/authorized_keys");
        let text = || std::fs::read_to_string(&path).unwrap();
        let mode =
            |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(add(&["ssh-ed25519 AAAAbir ben@ev"]), 1);
        assert_eq!(text(), "ssh-ed25519 AAAAbir ben@ev\n");
        assert_eq!((mode(&home.join(".ssh")), mode(&path)), (0o700, 0o600));
        assert_eq!(add(&["ssh-ed25519 AAAAbir baska@ad"]), 0, "aynı anahtar");
        // Son satırı yarım bırakılmış dosya: yeni anahtar kendi satırına yazılır.
        std::fs::write(&path, "# elle\nssh-rsa AAAAiki is").unwrap();
        std::fs::set_permissions(&path, PermissionsExt::from_mode(0o664)).unwrap();
        assert_eq!(add(&["ssh-rsa AAAAiki is", "ssh-ed25519 AAAAbir ben"]), 1);
        assert_eq!(
            text(),
            "# elle\nssh-rsa AAAAiki is\nssh-ed25519 AAAAbir ben\n"
        );
        assert_eq!(
            mode(&path),
            0o600,
            "başkasının yazabildiği dosyayı sshd okumaz"
        );
        std::fs::remove_dir_all(home).unwrap();
    }

    /// Nova root iken bir kullanıcının koyduğu bağ onu başka bir dosyaya
    /// yazdıramaz.
    #[cfg(unix)]
    #[test]
    fn a_link_is_not_followed() {
        use std::os::unix::fs::symlink;
        let home = folder("bag");
        let elsewhere = home.join("baska");
        std::fs::create_dir(&elsewhere).unwrap();
        let file = KeyFile {
            home: home.clone(),
            keys: vec!["ssh-ed25519 AAAAbir ben".into()],
        };
        symlink(&elsewhere, home.join(".ssh")).unwrap();
        assert!(file.add().is_err());
        assert!(!elsewhere.join("authorized_keys").exists());
        std::fs::remove_file(home.join(".ssh")).unwrap();
        std::fs::create_dir(home.join(".ssh")).unwrap();
        std::fs::write(home.join("hedef"), "").unwrap();
        symlink(home.join("hedef"), home.join(".ssh/authorized_keys")).unwrap();
        assert!(file.add().is_err());
        assert_eq!(std::fs::read_to_string(home.join("hedef")).unwrap(), "");
        std::fs::remove_dir_all(home).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn root_gives_the_files_to_their_owner() {
        use std::os::unix::fs::{chown, MetadataExt};
        if !rustix::process::geteuid().is_root() {
            return;
        }
        let home = folder("sahip");
        chown(&home, Some(12_345), Some(12_346)).unwrap();
        let file = KeyFile {
            home: home.clone(),
            keys: vec!["ssh-ed25519 AAAAbir ben".into()],
        };
        assert_eq!(file.add().unwrap(), 1);
        for path in [".ssh", ".ssh/authorized_keys"] {
            let owner = std::fs::metadata(home.join(path)).unwrap();
            assert_eq!((owner.uid(), owner.gid()), (12_345, 12_346), "{path}");
        }
        std::fs::remove_dir_all(home).unwrap();
    }
}
