//! Bir klasörün içini boşaltmak.
//!
//! Komutla yapılmaz: Windows'un silme komutları içerideki bağı izleyip başka
//! bir klasörü, belgelerini bile boşaltabilir.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// İçi boşaltılacak klasör.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub path: PathBuf,
    /// Bu kadar günden yeniler kalır; 0 ise hepsi gider.
    pub older: u64,
}

impl Folder {
    /// Klasörün içindekileri siler, kendisi kalır. Kullanılan dosya
    /// silinemez, yerinde kalır; bu bir sorun değildir.
    pub fn sweep(&self) -> io::Result<()> {
        match std::fs::symlink_metadata(&self.path) {
            Ok(facts) if facts.is_dir() => {}
            // Başka bir yere bağ: orası bu klasör değildir.
            Ok(_) => return Err(io::ErrorKind::InvalidInput.into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        }
        let kept = Duration::from_secs(self.older * 24 * 60 * 60);
        let kept_from = SystemTime::now().checked_sub(kept);
        let entries = std::fs::read_dir(&self.path)?;
        sweep(entries, kept_from.unwrap_or(SystemTime::UNIX_EPOCH));
        Ok(())
    }
}

/// `kept_from`dan eski dosyaları siler. Dönen değer bir şey silindi mi?
fn sweep(entries: std::fs::ReadDir, kept_from: SystemTime) -> bool {
    let mut swept = false;
    for entry in entries.flatten() {
        let path = entry.path();
        // Bağın gösterdiğine değil, kendisine bakılır; ikisi de yerinde kalır.
        let Ok(facts) = entry.metadata() else {
            continue;
        };
        if facts.is_dir() {
            swept |= sweep_inside(&path, kept_from);
        } else if facts.is_file() && facts.modified().is_ok_and(|at| at <= kept_from) {
            swept |= std::fs::remove_file(&path).is_ok();
        }
    }
    swept
}

fn sweep_inside(dir: &Path, kept_from: SystemTime) -> bool {
    let swept = std::fs::read_dir(dir).is_ok_and(|entries| sweep(entries, kept_from));
    if swept {
        // İçinde bir şey kaldıysa klasör silinmez.
        let _ = std::fs::remove_dir(dir);
    }
    swept
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-sweep-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn age(path: &Path, days: u64) {
        let at = SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60 + 60);
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(at).unwrap();
    }

    #[test]
    fn only_what_is_old_goes() {
        let dir = folder("eski");
        fs::create_dir_all(dir.join("a/b")).unwrap();
        for name in ["eski.tmp", "a/b/eski.tmp", "yeni.tmp", "a/yeni.tmp"] {
            fs::write(dir.join(name), "12345").unwrap();
        }
        age(&dir.join("eski.tmp"), 2);
        age(&dir.join("a/b/eski.tmp"), 2);
        let sweep = |older| Folder {
            path: dir.clone(),
            older,
        };
        sweep(1).sweep().unwrap();
        assert!(!dir.join("eski.tmp").exists());
        assert!(!dir.join("a/b").exists(), "boş kalan klasör de gider");
        assert!(dir.join("yeni.tmp").exists() && dir.join("a/yeni.tmp").exists());
        sweep(0).sweep().unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        assert!(dir.exists(), "klasörün kendisi kalır");
        fs::remove_dir_all(&dir).unwrap();
        assert!(sweep(0).sweep().is_ok(), "olmayan klasör zaten boştur");
    }

    /// Yeni kurulan bir programın boş klasörünü silmek onu bozabilir.
    #[test]
    fn a_folder_that_was_empty_stays() {
        let dir = folder("bos");
        fs::create_dir_all(dir.join("bos")).unwrap();
        let folder = Folder {
            path: dir.clone(),
            older: 1,
        };
        folder.sweep().unwrap();
        assert!(dir.join("bos").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let (dir, mine) = (folder("bag"), folder("belgeler"));
        fs::write(mine.join("roman.txt"), "bir").unwrap();
        std::os::unix::fs::symlink(&mine, dir.join("belgeler")).unwrap();
        let sweep = |path: PathBuf| Folder { path, older: 0 }.sweep();
        sweep(dir.clone()).unwrap();
        assert!(mine.join("roman.txt").exists());
        // Klasörün kendisi başka bir yere bağsa içine girilmez.
        let link = dir.join("temp");
        std::os::unix::fs::symlink(&mine, &link).unwrap();
        assert!(sweep(link).is_err());
        assert!(mine.join("roman.txt").exists());
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&mine).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn junctions_are_not_followed() {
        let (dir, mine) = (folder("bag"), folder("belgeler"));
        fs::write(mine.join("roman.txt"), "bir").unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(dir.join("belgeler"))
            .arg(&mine)
            .status()
            .unwrap();
        assert!(made.success());
        let folder = Folder {
            path: dir.clone(),
            older: 0,
        };
        folder.sweep().unwrap();
        assert!(mine.join("roman.txt").exists());
        let _ = fs::remove_dir_all(&dir);
        fs::remove_dir_all(&mine).unwrap();
    }
}
